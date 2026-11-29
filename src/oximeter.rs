use avr_device::interrupt;
use embedded_hal::{delay::DelayNs, i2c::I2c};
use lcd_lcm1602_i2c::sync_lcd::Lcd;
use max3010x::Max3010x;

use crate::{CONSOLE, heart_rate_tracker::HeartRateTracker, millis::millis, println};

#[derive(Default, Clone, Copy)]
struct RawSample {
    ir: u32,
    red: u32,
}

pub struct Oximeter<'a, I2C: I2c, Delay: DelayNs, const WINDOW_SIZE: usize> {
    sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::Oximeter>,
    lcd: &'a mut Lcd<'a, I2C, Delay>,
    hr_tracker: HeartRateTracker,
    sample_idx: usize,
    samples: [RawSample; WINDOW_SIZE],
}

impl<'a, I2C: I2c, Delay: DelayNs, const WINDOW_SIZE: usize> Oximeter<'a, I2C, Delay, WINDOW_SIZE> {
    pub fn init(
        sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::None>,
        lcd: &'a mut Lcd<'a, I2C, Delay>,
    ) -> Self {
        let sensor = sensor
            .into_oximeter()
            .expect("Can't convert device into oximeter");
        Self {
            sensor,
            lcd,
            hr_tracker: HeartRateTracker::init(),
            sample_idx: 0,
            samples: [Default::default(); WINDOW_SIZE],
        }
    }

    pub fn update(&mut self) {
        let mut fifo_data = [0u32; 2];
        if let Ok(read_count) = self.sensor.read_fifo(&mut fifo_data) {
            if read_count > 0 && fifo_data[0] != 0 && fifo_data[1] != 0 {
                let red = fifo_data[0] & 0x03_FFFF;
                let ir = fifo_data[1] & 0x03_FFFF;

                // Update BPM on every single IR sample (~50Hz)
                let current_bpm = self.hr_tracker.update(ir, millis());

                // Store samples for 1-second SpO2 window
                self.samples[self.sample_idx] = RawSample { ir, red };

                self.sample_idx += 1;

                if self.sample_idx == WINDOW_SIZE {
                    let mut line0 = crate::lcd_writer::LcdLine::new();
                    let mut line1 = crate::lcd_writer::LcdLine::new();

                    match (self.calculate_spo2(), current_bpm) {
                        (Some(spo2), Some(bpm)) => {
                            let _ = ufmt::uwrite!(line0, "BPM : {}", bpm);
                            let _ = ufmt::uwrite!(line1, "SpO2: {}%", spo2 as u32);

                            println!("BPM: {} ; SpO2: {}%", bpm, spo2 as u32);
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
                    let _ = self.lcd.set_cursor(0, 0);
                    let _ = self.lcd.write_str(line0.as_str());
                    let _ = self.lcd.set_cursor(1, 0);
                    let _ = self.lcd.write_str(line1.as_str());

                    self.sample_idx = 0;
                }
            }
        }
        arduino_hal::delay_ms(10);
    }

    pub fn config_sensor<
        'b,
        F: FnMut(
            &'b mut Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::Oximeter>,
        ),
    >(
        &'b mut self,
        mut f: F,
    ) {
        f(&mut self.sensor)
    }

    fn calculate_spo2(&self) -> Option<f32> {
        // INFO: We don't need this as we are using constant fixed number of samples.
        // let n = self.samples.len();
        // if n == 0 {
        //     return None;
        // }

        // 1. Calculate DC (Mean)
        let (dc_red, dc_ir) = self
            .samples
            .iter()
            .fold((0, 0), |(prev_red, prev_ir), &RawSample { ir, red }| {
                (prev_red + red, prev_ir + ir)
            });
        let (dc_red, dc_ir) = (
            (dc_red as f32) / WINDOW_SIZE as f32,
            dc_ir as f32 / WINDOW_SIZE as f32,
        );

        // Finger-off check (adjust threshold based on your ~104 baseline)
        if dc_ir < 5_000.0 || dc_red < 5_000.0 {
            return None;
        }

        // 2. Calculate AC (RMS of signal minus DC)
        let (ac_red_sq_sum, ac_ir_sq_sum) = self
            .samples
            .iter()
            .map(|&RawSample { ir, red }| {
                let red_diff = (red as f32) - dc_red;
                let ir_diff = (ir as f32) - dc_ir;
                (red_diff * red_diff, ir_diff * ir_diff)
            })
            .fold((0.0, 0.0), |acc, d| (acc.0 + d.0, acc.1 + d.1));

        let ac_red = unsafe { core::intrinsics::sqrtf32(ac_red_sq_sum / WINDOW_SIZE as f32) }; // Use .sqrt() if using std
        let ac_ir = unsafe { core::intrinsics::sqrtf32(ac_ir_sq_sum / WINDOW_SIZE as f32) };

        let r = (ac_red / dc_red) / (ac_ir / dc_ir);

        // 4. Maxim Quadratic Calibration Curve
        let spo2 = -45.060 * (r * r) + 30.354 * r + 94.845;
        // Some(spo2)
        Some(spo2.clamp(0.0, 100.0))
    }
}
