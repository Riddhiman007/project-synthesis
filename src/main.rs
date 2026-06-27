#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

use embedded_hal::delay;
use panic_halt as _;
use max3010x::Max3010x;
use ufmt::{uWrite, uwriteln};
use millis::{millis, millis_init};
use crate::sensor::Sensor;
mod millis;
mod sensor;

const LCD_ADDRESS:u8 = 0x27;
#[arduino_hal::entry]
fn main()->! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let mut serial = arduino_hal::default_serial!(dp, pins, 57600);
    uwriteln!(&mut serial, "Initiating device...");

    millis_init(dp.TC0);
    unsafe {
        avr_device::interrupt::enable();
    }
    let mut i2c = arduino_hal::i2c::I2c::new(dp.TWI, pins.a4.into_pull_up_input(), pins.a5.into_pull_up_input(), 50000);
    // let mut expander = port_expander::Pcf8574::new(i2c, false, false, false);
let mut delay = arduino_hal::Delay::new();
    // let mut lcd = ag_lcd::LcdDisplay::new_pcf8574(&mut expander, delay).with_blink(ag_lcd::Blink::On).build();
    // lcd.set_position(1, 1);
    // lcd.print("hello");

    let mut lcd = lcd_lcm1602_i2c::sync_lcd::Lcd::new(&mut i2c, &mut delay)
        .with_address(LCD_ADDRESS)
        .with_cursor_on(true) // no visible cursos
        .with_rows(2) // two rows
        .init().unwrap();
    lcd.write_str("Hello. how are you");
    loop {
        ufmt::uwriteln!(&mut serial , "help");
        ufmt::uwriteln!(&mut serial, "millis: {}", millis());
        // let mut sample = [0;2];
        // match oximeter.read_fifo(&mut sample){
        //     Ok(d)=>{
        //         sensor.update(sample[0], sample[1]);
        //     },
        //     Err(err)=>{}
        // }
        // uwriteln!(&mut serial, "Spo2: {:?}%",sensor.spo2());
        // uwriteln!(&mut serial, "Heart rate: {:?} bpm", sensor.beat());
        arduino_hal::delay_ms(1000);
    }
}
