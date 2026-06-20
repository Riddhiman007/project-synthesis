#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

use panic_halt as _;
use max3010x::Max3010x;
use ufmt::uwriteln;
use millis::{millis, millis_init};
use crate::sensor::Sensor;
mod millis;
mod sensor;

#[arduino_hal::entry]
fn main()->! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let mut serial = arduino_hal::default_serial!(dp, pins, 57600);
    uwriteln!(&mut serial, "Initiating device...");
    let i2c = arduino_hal::i2c::I2c::new(dp.TWI, pins.a4.into_pull_up_input(), pins.a5.into_pull_up_input(), 50000);
    let mut oximeter = Max3010x::new_max30102(i2c).into_oximeter().unwrap();
    let mut sensor = Sensor::init();
    uwriteln!(&mut serial, "Sensor calculation code initialized");
    millis_init(dp.TC0);
    unsafe {
        avr_device::interrupt::enable();
    }

    loop {

        let mut sample = [0;2];
        match oximeter.read_fifo(&mut sample){
            Ok(d)=>{
                sensor.update(sample[0], sample[1]);
            },
            Err(err)=>{}
        }
        uwriteln!(&mut serial, "Spo2: {:?}%",sensor.spo2());
        uwriteln!(&mut serial, "Heart rate: {:?} bpm", sensor.beat());
        arduino_hal::delay_ms(10);
    }
}


// #[arduino_hal::entry]
// fn main() -> ! {
//     let dp = arduino_hal::Peripherals::take().unwrap();
//     let pins = arduino_hal::pins!(dp);

//     /*
//      * For examples (and inspiration), head to
//      *
//      *     https://github.com/Rahix/avr-hal/tree/main/examples
//      *
//      * NOTE: Not all examples were ported to all boards!  There is a good chance though, that code
//      * for a different board can be adapted for yours.  The Arduino Uno currently has the most
//      * examples available.
//      */

//     let mut led = pins.d13.into_output();

//     loop {
//         led.toggle();

//         arduino_hal::delay_ms(1000);
//     }
// }
