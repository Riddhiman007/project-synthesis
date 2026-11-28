#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

use crate::sensor::{Sensor, SpO2Calculator};
use avr_device::interrupt;
use core::cell::RefCell;
use millis::{millis, millis_init};
use panic_halt as _;
use ufmt::uwriteln;
mod millis;
mod sensor;

const LCD_ADDRESS: u8 = 0x27;
/// alpha = 224/256
const NUMERATOR_ALPHA: u8 = 224;
/// 256 - NUMERATOR_ALPHA
const ONE_MINUS_NUMERATOR_ALPHA: u8 = 32;
type Console = arduino_hal::hal::usart::Usart0<arduino_hal::DefaultClock>;
static CONSOLE: interrupt::Mutex<RefCell<Option<Console>>> =
    interrupt::Mutex::new(RefCell::new(None));

const WINDOW_SIZE: usize = 50;
#[arduino_hal::entry]
fn main() -> ! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let mut serial = arduino_hal::default_serial!(dp, pins, 57600);
    put_console(serial);
    let mut d8 = pins.d8.into_output();
    let mut d9 = pins.d9.into_output();
    d8.set_high();
    d9.set_high();

    millis_init(dp.TC0);
    unsafe {
        avr_device::interrupt::enable();
    }
    let i2c = arduino_hal::i2c::I2c::new(
        dp.TWI,
        pins.a4.into_pull_up_input(),
        pins.a5.into_pull_up_input(),
        50000,
    );
    let i2c_ref = RefCell::new(i2c);

    let mut delay = arduino_hal::Delay::new();
    let mut lcd_i2c = embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref);
    let mut lcd = lcd_lcm1602_i2c::sync_lcd::Lcd::new(&mut lcd_i2c, &mut delay)
        .with_address(LCD_ADDRESS)
        .with_cursor_on(true) // no visible cursos
        .with_rows(2) // two rows
        .init()
        .unwrap();
    lcd.set_cursor(0, 1);

    let mut sensor_calc = Sensor::init();

    let mut sensor =
        max3010x::Max3010x::new_max30102(embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref));
    let res = sensor
        .get_revision_id()
        .inspect_err(oximeter_error_handler)
        .unwrap();
    let mut oximeter = sensor.into_oximeter().unwrap();
    let _ = oximeter.clear_fifo();
    println!("{}", res);
    let _ = oximeter.set_pulse_amplitude(max3010x::Led::All, 0x1F);
    let _ = oximeter.set_adc_range(max3010x::AdcRange::Fs16k);
    let _ = oximeter.set_sampling_rate(max3010x::SamplingRate::Sps50);
    let _ = oximeter.set_pulse_width(max3010x::LedPulseWidth::Pw411);
    let mut hr_tracker = HeartRateTracker::new();
    let mut current_bpm: Option<u32> = None;
    let mut red_buf = [0u32; WINDOW_SIZE];
    let mut ir_buf = [0u32; WINDOW_SIZE];
    let mut idx = 0;

    loop {
        let mut fifo_data = [0u32; 2];
        if let Ok(read_count) = oximeter.read_fifo(&mut fifo_data) {
            if read_count > 0 && fifo_data[0] != 0 && fifo_data[1] != 0 {
                let red = fifo_data[0] & 0x03_FFFF;
                let ir = fifo_data[1] & 0x03_FFFF;

                // Update BPM on every single IR sample (~50Hz)
                current_bpm = hr_tracker.update(ir, millis());

                // Store samples for 1-second SpO2 window
                red_buf[idx] = red;
                ir_buf[idx] = ir;
                idx += 1;

                // Inside your `if idx == WINDOW_SIZE` block:
                if idx == WINDOW_SIZE {
                    let mut line0 = LcdLine::new();
                    let mut line1 = LcdLine::new();

                    match (calculate_spo2(&red_buf, &ir_buf), current_bpm) {
                        (Some(spo2), Some(bpm)) => {
                            let _ = ufmt::uwrite!(line0, "BPM : {}", bpm);
                            let _ = ufmt::uwrite!(line1, "SpO2: {}%", spo2 as u32);
                            println!("BPM: {} | SpO2: {}%", bpm, spo2 as u32);
                        }
                        (Some(spo2), None) => {
                            let _ = ufmt::uwrite!(line0, "BPM : --");
                            let _ = ufmt::uwrite!(line1, "SpO2: {}%", spo2 as u32);
                        }
                        _ => {
                            let _ = ufmt::uwrite!(line0, "Place Finger");
                            let _ = ufmt::uwrite!(line1, "on Sensor...");
                        }
                    }

                    // Row 0 = Top line, Row 1 = Bottom line
                    let _ = lcd.set_cursor(0, 0);
                    let _ = lcd.write_str(line0.as_str());
                    let _ = lcd.set_cursor(1, 0);
                    let _ = lcd.write_str(line1.as_str());

                    idx = 0;
                }
            }
        }
        arduino_hal::delay_ms(10);
    }

    // let mut fifo_data = [0u32; 2];
    // loop {
    //     let mut fifo_data = [0u32; 2];
    //     if let Ok(read_count) = oximeter.read_fifo(&mut fifo_data) {
    //         // Ensure a complete Red + IR pair was actually read
    //         if read_count > 0 && fifo_data[0] != 0 && fifo_data[1] != 0 {
    //             red_buf[idx] = fifo_data[0] & 0x03_FFFF;
    //             ir_buf[idx] = fifo_data[1] & 0x03_FFFF;
    //             idx += 1;

    //             if idx == WINDOW_SIZE {
    //                 match calculate_spo2(&red_buf, &ir_buf) {
    //                     Some(spo2) => {
    //                         println!("SpO2: {}%", spo2 as u32);
    //                     }
    //                     None => {
    //                         println!("Place finger on sensor");
    //                     }
    //                 }
    //                 idx = 0;
    //             }
    //         }
    //     }
    //     arduino_hal::delay_ms(10);
    // }
}

/// Calculates SpO2 percentage from a buffer of raw masked Red and IR samples.
/// Recommended buffer size: 100 to 200 samples (1–2 seconds at 100Hz).
pub fn calculate_spo2(red_buf: &[u32], ir_buf: &[u32]) -> Option<f32> {
    let n = red_buf.len() as f32;
    if n == 0.0 || red_buf.len() != ir_buf.len() {
        return None;
    }

    // 1. Calculate DC (Mean)
    let dc_red = red_buf.iter().map(|&x| x as f32).sum::<f32>() / n;
    let dc_ir = ir_buf.iter().map(|&x| x as f32).sum::<f32>() / n;

    // Finger-off check (adjust threshold based on your ~104 baseline)
    if dc_ir < 5_000.0 || dc_red < 5_000.0 {
        return None;
    }

    // 2. Calculate AC (RMS of signal minus DC)
    let ac_red_sq_sum: f32 = red_buf
        .iter()
        .map(|&x| {
            let diff = (x as f32) - dc_red;
            diff * diff
        })
        .sum();
    let ac_ir_sq_sum: f32 = ir_buf
        .iter()
        .map(|&x| {
            let diff = (x as f32) - dc_ir;
            diff * diff
        })
        .sum();

    let ac_red = libm::sqrtf(ac_red_sq_sum / n); // Use .sqrt() if using std
    let ac_ir = libm::sqrtf(ac_ir_sq_sum / n);

    // 3. Ratio of Ratios (R)
    let r = (ac_red / dc_red) / (ac_ir / dc_ir);

    // 4. Maxim Quadratic Calibration Curve
    let spo2 = -45.060 * (r * r) + 30.354 * r + 94.845;

    Some(spo2.clamp(0.0, 100.0))
}
fn oximeter_error_handler<E: ufmt::uDebug>(d: &max3010x::Error<E>) {
    match d {
        max3010x::Error::I2C(_e) => {
            println!("{:?}", _e);

            println!("I2c error");
        }
        max3010x::Error::InvalidArguments => {
            println!("Invalid arguments");
        }
    }
}
#[macro_export]
macro_rules! print {
    ($($t:tt)*) => {
        interrupt::free(
            |cs| {
                if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
                    let _ = ufmt::uwrite!(console, $($t)*);
                }
            },
        )
    };
}

#[macro_export]
macro_rules! println {
    ($($t:tt)*) => {
        interrupt::free(
            |cs| {
                if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
                    let _ = ufmt::uwriteln!(console, $($t)*);
                }
            },
        )
    };
}

fn put_console(console: Console) {
    interrupt::free(|cs| {
        *CONSOLE.borrow(cs).borrow_mut() = Some(console);
    })
}
pub struct HeartRateTracker {
    dc_estimate: i32,
    ac_filtered: i32,
    prev_ac: i32,
    peak_level: i32,
    last_beat_ms: u32,
    bpm_avg: u32,
}

impl HeartRateTracker {
    pub const fn new() -> Self {
        Self {
            dc_estimate: 0,
            ac_filtered: 0,
            prev_ac: 0,
            peak_level: 80,
            last_beat_ms: 0,
            bpm_avg: 0,
        }
    }

    pub fn update(&mut self, ir: u32, now_ms: u32) -> Option<u32> {
        if ir < 5_000 {
            self.dc_estimate = 0;
            self.ac_filtered = 0;
            self.prev_ac = 0;
            self.peak_level = 80;
            self.last_beat_ms = 0;
            self.bpm_avg = 0;
            return None;
        }

        let ir_i32 = ir as i32;

        // 1. Faster DC tracking (alpha = 1/8) so finger pressure shifts recover quickly
        if self.dc_estimate == 0 {
            self.dc_estimate = ir_i32;
        } else {
            self.dc_estimate += (ir_i32 - self.dc_estimate) >> 3;
        }

        // 2. Smooth high-frequency jitter on the AC wave
        let raw_ac = ir_i32 - self.dc_estimate;
        self.ac_filtered = (self.ac_filtered + raw_ac) >> 1;

        // Track dynamic peak height and slowly decay it so shallow beats aren't missed
        if self.ac_filtered > self.peak_level {
            self.peak_level = self.ac_filtered;
        } else {
            self.peak_level = (self.peak_level * 31) >> 5; // Gentle decay
            if self.peak_level < 30 {
                self.peak_level = 30;
            }
        }

        // Adaptive threshold = 50% of recent pulse height (ignores the smaller dicrotic notch)
        let threshold = self.peak_level >> 1;
        let delta = now_ms.wrapping_sub(self.last_beat_ms);

        // 3. Refractory period (delta >= 400ms caps false double-beats above 150 BPM)
        if self.prev_ac < threshold && self.ac_filtered >= threshold && delta >= 400 {
            if delta <= 1500 {
                let instant_bpm = 60_000 / delta;
                if self.bpm_avg == 0 {
                    self.bpm_avg = instant_bpm;
                } else {
                    self.bpm_avg = (self.bpm_avg * 3 + instant_bpm) / 4;
                }
            }
            self.last_beat_ms = now_ms;
        }

        self.prev_ac = self.ac_filtered;

        if self.bpm_avg > 0 {
            Some(self.bpm_avg)
        } else {
            None
        }
    }
}

struct LcdLine {
    buf: [u8; 16],
    pos: usize,
}

impl LcdLine {
    fn new() -> Self {
        Self {
            buf: [b' '; 16], // Pre-fill with spaces to automatically clear old text
            pos: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf).unwrap_or("                ")
    }
}

impl ufmt::uWrite for LcdLine {
    type Error = ();
    fn write_str(&mut self, s: &str) -> Result<(), ()> {
        for &b in s.as_bytes() {
            if self.pos < 16 {
                self.buf[self.pos] = b;
                self.pos += 1;
            }
        }
        Ok(())
    }
}
