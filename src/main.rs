#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]
#![feature(core_intrinsics)]

use avr_device::interrupt;
use core::cell::RefCell;
use heart_rate_tracker::{HeartRateTracker, calculate_spo2};
use millis::{millis, millis_init};
use panic_halt as _;
mod heart_rate_tracker;
mod lcd_writer;
mod millis;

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
    let serial = arduino_hal::default_serial!(dp, pins, 57600);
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
    let mut current_bpm: Option<u32>;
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

                if idx == WINDOW_SIZE {
                    let mut line0 = lcd_writer::LcdLine::new();
                    let mut line1 = lcd_writer::LcdLine::new();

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
        // arduino_hal::delay_ms(10);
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
