//! O Ced sem placa de vídeo: o processador desenha a janela, igual, em computadores onde o OpenGL falta ou falha.
pub mod choose;
pub mod damage;
mod fan;
pub mod raster;
mod ui;
#[cfg(any(windows, test))]
pub mod shifted;
pub mod watch;
pub mod window;

#[cfg(test)]
mod raster_tests;
#[cfg(test)]
mod bench_tests;
