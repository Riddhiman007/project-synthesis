use core::marker::PhantomData;

use avr_device::interrupt;
use embedded_hal::i2c::I2c;
use lcd_lcm1602_i2c::sync_lcd::Lcd;
use max3010x::Max3010x;

use crate::{CONSOLE, heart_rate_tracker::HeartRateTracker, millis::millis, println};

pub type FixedBatchOximter<'a, I2C: I2c, const WINDOW_SIZE: usize> = Oximeter<
    'a,
    I2C,
    FixedBatchSpo2Updater,
    FixedBatchFifoCollector<WINDOW_SIZE>,
    FixedBatchSpo2Calculator<WINDOW_SIZE>,
>;

impl<'a, I2C: I2c, const WINDOW_SIZE: usize> FixedBatchOximter<'a, I2C, WINDOW_SIZE> {
    pub fn init(
        sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::None>,
        lcd: &'a mut Lcd<'a, I2C, arduino_hal::Delay>,
    ) -> Self {
        let sensor = sensor.into_oximeter().expect("Failed to init oximeter");
        Self {
            _updater: PhantomData,
            fifo_collector: FixedBatchFifoCollector {
                current_sample: Default::default(),
                idx: 0,
                is_collecting_data: false,
                samples: [Default::default(); WINDOW_SIZE],
            },
            hr_tracker: HeartRateTracker::init(),
            lcd,
            sensor,
            spo2_calculator: FixedBatchSpo2Calculator,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct RawSample {
    ir: u32,
    red: u32,
}

pub struct Oximeter<'a, I2C, Updater, FifoCollector, Spo2Calculator>
where
    I2C: I2c,
    Updater: ImplUpdater<'a, FifoCollector, Spo2Calculator, I2C>,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Spo2Calculator: ImplSpo2Calculate,
{
    sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::Oximeter>,
    lcd: &'a mut Lcd<'a, I2C, arduino_hal::Delay>,
    hr_tracker: HeartRateTracker,
    spo2_calculator: Spo2Calculator,
    fifo_collector: FifoCollector,
    _updater: PhantomData<Updater>,
}

impl<'a, I2C: I2c, Updater, FifoCollector, Spo2Calculator>
    Oximeter<'a, I2C, Updater, FifoCollector, Spo2Calculator>
where
    Spo2Calculator: ImplSpo2Calculate,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Updater: ImplUpdater<'a, FifoCollector, Spo2Calculator, I2C>,
{
    pub fn new(
        sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::None>,
        lcd: &'a mut Lcd<'a, I2C, arduino_hal::Delay>,
        fifo_collector: FifoCollector,
        spo2_calculator: Spo2Calculator,
    ) -> Self {
        let sensor = sensor
            .into_oximeter()
            .expect("Can't convert device into oximeter");
        Self {
            sensor,
            lcd,
            hr_tracker: HeartRateTracker::init(),
            spo2_calculator,
            fifo_collector,
            _updater: PhantomData,
        }
    }

    pub fn update(&mut self) {
        Updater::update(self);
        // let mut fifo_data = [0u32; 2];
        // if let Ok(read_count) = self.sensor.read_fifo(&mut fifo_data) {
        //     if read_count > 0 && fifo_data[0] != 0 && fifo_data[1] != 0 {
        //         let red = fifo_data[0] & 0x03_FFFF;
        //         let ir = fifo_data[1] & 0x03_FFFF;

        //         // Update BPM on every single IR sample (~50Hz)
        //         let current_bpm = self.hr_tracker.update(ir, millis());

        //         // Store samples for 1-second SpO2 window
        //         self.samples[self.sample_idx] = RawSample { ir, red };

        //         self.sample_idx += 1;

        //         if self.sample_idx == WINDOW_SIZE {
        //             let mut line0 = crate::lcd_writer::LcdLine::new();
        //             let mut line1 = crate::lcd_writer::LcdLine::new();

        //             match (self.calculate_spo2(), current_bpm) {
        //                 (Some(spo2), Some(bpm)) => {
        //                     let _ = ufmt::uwrite!(line0, "BPM : {}", bpm);
        //                     let _ = ufmt::uwrite!(line1, "SpO2: {}%", spo2 as u32);

        //                     println!("BPM: {} ; SpO2: {}%", bpm, spo2 as u32);
        //                 }
        //                 (Some(spo2), None) => {
        //                     let _ = ufmt::uwrite!(line0, "BPM : --");
        //                     let _ = ufmt::uwrite!(line1, "SpO2: {}%", spo2 as u32);
        //                 }
        //                 _ => {
        //                     let _ = ufmt::uwrite!(line0, "Place Finger");
        //                     let _ = ufmt::uwrite!(line1, "on Sensor...");
        //                 }
        //             }

        //             // Row 0 = Top line, Row 1 = Bottom line
        //             let _ = self.lcd.set_cursor(0, 0);
        //             let _ = self.lcd.write_str(line0.as_str());
        //             let _ = self.lcd.set_cursor(1, 0);
        //             let _ = self.lcd.write_str(line1.as_str());

        //             self.sample_idx = 0;
        //         }
        //     }
        // }
        // arduino_hal::delay_ms(10);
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
}

trait ImplUpdater<
    'a,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Spo2Calculator: ImplSpo2Calculate,
    I2C: I2c,
>: Sized
{
    fn update(oximeter: &mut Oximeter<'a, I2C, Self, FifoCollector, Spo2Calculator>);
}

trait ImplFifoCollector<'a, I2C: I2c> {
    fn collect_fifo_data(
        &'a mut self,
        sensor: &'a mut Max3010x<
            I2C,
            max3010x::marker::ic::Max30102,
            max3010x::marker::mode::Oximeter,
        >,
    );
}

trait ImplSpo2Calculate {
    type Config;
    fn calculate_spo2(&self, config: Self::Config) -> Option<f32>;
}

pub struct FixedBatchSpo2Updater;

impl<'a, I2C: I2c, const WINDOW_SIZE: usize>
    ImplUpdater<
        'a,
        FixedBatchFifoCollector<WINDOW_SIZE>,
        FixedBatchSpo2Calculator<WINDOW_SIZE>,
        I2C,
    > for FixedBatchSpo2Updater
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
            FixedBatchFifoCollector<WINDOW_SIZE>,
            FixedBatchSpo2Calculator<WINDOW_SIZE>,
        >,
    ) {
        fifo_collector.collect_fifo_data(sensor);
        if fifo_collector.is_collecting_data {
            let bpm = hr_tracker.update(fifo_collector.current_sample.ir, millis());
            if fifo_collector.idx == WINDOW_SIZE {
                let mut line0 = crate::lcd_writer::LcdLine::new();
                let mut line1 = crate::lcd_writer::LcdLine::new();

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
    }
}

pub struct FixedBatchFifoCollector<const WINDOW_SIZE: usize = 50> {
    samples: [RawSample; WINDOW_SIZE],
    current_sample: RawSample,
    idx: usize,
    is_collecting_data: bool,
}

impl<'a, I2C: I2c, const WINDOW_SIZE: usize> ImplFifoCollector<'a, I2C>
    for FixedBatchFifoCollector<WINDOW_SIZE>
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

pub struct FixedBatchSpo2Calculator<const WINDOW_SIZE: usize>;
impl<const WINDOW_SIZE: usize> ImplSpo2Calculate for FixedBatchSpo2Calculator<WINDOW_SIZE> {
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

        let ac_red = unsafe { core::intrinsics::sqrtf32(ac_red_sq_sum / WINDOW_SIZE as f32) }; // Use .sqrt() if using std
        let ac_ir = unsafe { core::intrinsics::sqrtf32(ac_ir_sq_sum / WINDOW_SIZE as f32) };

        let r = (ac_red / dc_red) / (ac_ir / dc_ir);

        // 4. Maxim Quadratic Calibration Curve
        let spo2 = -45.060 * (r * r) + 30.354 * r + 94.845;
        // Some(spo2)
        Some(spo2.clamp(0.0, 100.0))
    }
}
