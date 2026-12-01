use embedded_hal::i2c::I2c;
use max3010x::Max3010x;
use oximeter_core::*;
use utils::{millis, println};

pub type FixedWindowOximeter<'a, I2C, const WINDOW_SIZE: usize, HrTracker> = Oximeter<
    'a,
    I2C,
    FixedWindowSpo2Updater,
    FixedWindowFifoCollector<WINDOW_SIZE>,
    FixedWindowSpo2Calculator<WINDOW_SIZE>,
    HrTracker,
>;

#[derive(Default)]
pub struct FixedWindowSpo2Updater;

impl<'a, I2C: I2c, HrTracker: ImplHeartRateTracker, const WINDOW_SIZE: usize>
    ImplUpdater<
        'a,
        FixedWindowFifoCollector<WINDOW_SIZE>,
        FixedWindowSpo2Calculator<WINDOW_SIZE>,
        HrTracker,
        I2C,
    > for FixedWindowSpo2Updater
{
    fn update(
        Oximeter {
            sensor,
            lcd,
            hr_tracker,
            spo2_calculator,

            fifo_collector,
            ..
        }: &mut Oximeter<
            'a,
            I2C,
            Self,
            FixedWindowFifoCollector<WINDOW_SIZE>,
            FixedWindowSpo2Calculator<WINDOW_SIZE>,
            HrTracker,
        >,
    ) {
        fifo_collector.collect_fifo_data(sensor);
        if fifo_collector.is_collecting_data {
            let bpm = hr_tracker.update_heart_rate(fifo_collector.current_sample.ir, millis());
            if fifo_collector.idx == WINDOW_SIZE {
                let mut line0 = utils::LcdLine::new();
                let mut line1 = utils::LcdLine::new();

                match (spo2_calculator.calculate_spo2(fifo_collector.samples), bpm) {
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
                let _ = lcd.set_cursor(0, 0);
                let _ = lcd.write_str(line0.as_str());
                let _ = lcd.set_cursor(1, 0);
                let _ = lcd.write_str(line1.as_str());

                fifo_collector.idx = 0;
            }
        }
        arduino_hal::delay_ms(10);
    }
}

pub struct FixedWindowFifoCollector<const WINDOW_SIZE: usize = 50> {
    samples: [RawSample; WINDOW_SIZE],
    current_sample: RawSample,
    idx: usize,
    is_collecting_data: bool,
}

impl<const WINDOW_SIZE: usize> Default for FixedWindowFifoCollector<WINDOW_SIZE> {
    fn default() -> Self {
        Self {
            current_sample: RawSample { ir: 80, red: 80 },
            is_collecting_data: false,
            idx: 0,
            samples: [Default::default(); WINDOW_SIZE],
        }
    }
}

impl<'a, I2C: I2c, const WINDOW_SIZE: usize> ImplFifoCollector<'a, I2C>
    for FixedWindowFifoCollector<WINDOW_SIZE>
{
    fn collect_fifo_data(
        &'a mut self,
        sensor: &'a mut Max3010x<
            I2C,
            max3010x::marker::ic::Max30102,
            max3010x::marker::mode::Oximeter,
        >,
    ) {
        let mut fifo_data = [0u32; 2];
        if let Ok(read_count) = sensor.read_fifo(&mut fifo_data) {
            if read_count > 0 && fifo_data[0] != 0 && fifo_data[1] != 0 {
                self.is_collecting_data = true;
                let red = fifo_data[0] & 0x03_FFFF;
                let ir = fifo_data[1] & 0x03_FFFF;
                self.current_sample = RawSample { ir, red };
                // Store samples for 1-second SpO2 window
                self.samples[self.idx] = self.current_sample;

                self.idx += 1;
            } else {
                self.is_collecting_data = false;
            }
        } else {
            self.is_collecting_data = false;
        }
    }
}

#[derive(Default)]
pub struct FixedWindowSpo2Calculator<const WINDOW_SIZE: usize>;
impl<const WINDOW_SIZE: usize> ImplSpo2Calculate for FixedWindowSpo2Calculator<WINDOW_SIZE> {
    type Config = [RawSample; WINDOW_SIZE];
    fn calculate_spo2(&self, samples: Self::Config) -> Option<f32> {
        // INFO: We don't need this as we are using constant fixed number of samples.
        // let n = self.samples.len();
        // if n == 0 {
        //     return None;
        // }

        // 1. Calculate DC (Mean)
        let (dc_red, dc_ir) = samples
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
        let (ac_red_sq_sum, ac_ir_sq_sum) = samples
            .iter()
            .map(|&RawSample { ir, red }| {
                let red_diff = (red as f32) - dc_red;
                let ir_diff = (ir as f32) - dc_ir;
                (red_diff * red_diff, ir_diff * ir_diff)
            })
            .fold((0.0, 0.0), |acc, d| (acc.0 + d.0, acc.1 + d.1));

        let ac_red = libm::sqrtf(ac_red_sq_sum / WINDOW_SIZE as f32);
        let ac_ir = libm::sqrtf(ac_ir_sq_sum / WINDOW_SIZE as f32);

        let r = (ac_red / dc_red) / (ac_ir / dc_ir);

        // 4. Maxim Quadratic Calibration Curve
        let spo2 = -45.060 * (r * r) + 30.354 * r + 94.845;
        // Some(spo2)
        Some(spo2.clamp(0.0, 100.0))
    }
}
