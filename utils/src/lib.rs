#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]
pub mod console;
mod lcd_writer;
mod millis;
pub use lcd_writer::LcdLine;

pub use millis::{millis, millis_init};
mod test {}
