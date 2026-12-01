#![no_std]
use core::marker::PhantomData;

use embedded_hal::i2c::I2c;
use lcd_lcm1602_i2c::sync_lcd::Lcd;
use max3010x::Max3010x;

#[derive(Default, Clone, Copy)]
pub struct RawSample {
    pub ir: u32,
    pub red: u32,
}

pub struct Oximeter<'a, I2C, Updater, FifoCollector, Spo2Calculator, HeartRateTracker>
where
    I2C: I2c,
    Updater: ImplUpdater<'a, FifoCollector, Spo2Calculator, HeartRateTracker, I2C>,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Spo2Calculator: ImplSpo2Calculate,
    HeartRateTracker: ImplHeartRateTracker,
{
    pub sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::Oximeter>,
    pub lcd: &'a mut Lcd<'a, I2C, arduino_hal::Delay>,
    pub hr_tracker: HeartRateTracker,
    pub spo2_calculator: Spo2Calculator,
    pub fifo_collector: FifoCollector,
    pub __updater: PhantomData<Updater>,
}

impl<'a, I2C: I2c, Updater, FifoCollector, Spo2Calculator, HeartRateTracker>
    Oximeter<'a, I2C, Updater, FifoCollector, Spo2Calculator, HeartRateTracker>
where
    Spo2Calculator: ImplSpo2Calculate,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Updater: ImplUpdater<'a, FifoCollector, Spo2Calculator, HeartRateTracker, I2C>,
    HeartRateTracker: ImplHeartRateTracker,
{
    pub fn new(
        sensor: Max3010x<I2C, max3010x::marker::ic::Max30102, max3010x::marker::mode::None>,
        lcd: &'a mut Lcd<'a, I2C, arduino_hal::Delay>,
        fifo_collector: FifoCollector,
        spo2_calculator: Spo2Calculator,
        hr_tracker: HeartRateTracker,
    ) -> Self {
        let sensor = sensor
            .into_oximeter()
            .expect("Can't convert device into oximeter");
        Self {
            sensor,
            lcd,
            hr_tracker,
            spo2_calculator,
            fifo_collector,
            __updater: PhantomData,
        }
    }

    pub fn update(&mut self) {
        Updater::update(self);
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

pub trait ImplHeartRateTracker {
    fn update_heart_rate(&mut self, ir: u32, now_ms: u32) -> Option<u32>;
}

pub trait ImplUpdater<
    'a,
    FifoCollector: ImplFifoCollector<'a, I2C>,
    Spo2Calculator: ImplSpo2Calculate,
    HeartRateTracker: ImplHeartRateTracker,
    I2C: I2c,
>: Sized
{
    fn update(
        oximeter: &mut Oximeter<'a, I2C, Self, FifoCollector, Spo2Calculator, HeartRateTracker>,
    );
}

pub trait ImplFifoCollector<'a, I2C: I2c> {
    fn collect_fifo_data(
        &'a mut self,
        sensor: &'a mut Max3010x<
            I2C,
            max3010x::marker::ic::Max30102,
            max3010x::marker::mode::Oximeter,
        >,
    );
}

pub trait ImplSpo2Calculate {
    type Config;
    fn calculate_spo2(&self, config: Self::Config) -> Option<f32>;
}

mod test {}
