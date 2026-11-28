mod beat_detector;
mod spo2;

use beat_detector::BeatDetector;
use embedded_hal::i2c::I2c;
pub use spo2::SpO2Calculator;
pub struct Sensor {
    ir: SpO2Calculator,
    red: SpO2Calculator,
    beat_detector: BeatDetector,
    r: u32,
}

impl Sensor {
    pub fn init() -> Self {
        Self {
            ir: SpO2Calculator::init(),
            red: SpO2Calculator::init(),
            beat_detector: BeatDetector::init(),
            r: 0,
        }
    }

    #[inline(always)]
    pub fn update(&mut self, ir: u32, red: u32) {
        // update to current values.
        self.ir.update(ir);
        self.red.update(red);

        let ac_red = self.red.ac() as u32;
        let dc_red = self.red.dc() as u32;
        let ac_ir = self.ir.ac() as u32;
        let dc_ir = self.ir.dc() as u32;
        // calculate min max to get heartbeat
        if ac_red != 0 && ac_ir != 0 && dc_ir != 0 && dc_red != 0 {
            self.beat_detector.update(dc_ir);
            self.r = (ac_red.saturating_mul(dc_ir)).saturating_div(dc_red.saturating_mul(ac_ir));
        }
    }

    pub fn ir(&self) -> &SpO2Calculator {
        &self.ir
    }

    pub fn red(&self) -> &SpO2Calculator {
        &self.red
    }

    /// the empirical formula spo2 = 110-25R is used
    pub fn spo2(&self) -> u32 {
        110 - 25 * self.r
    }

    pub fn beat(&self) -> u32 {
        self.beat_detector.get_beat()
    }
}
