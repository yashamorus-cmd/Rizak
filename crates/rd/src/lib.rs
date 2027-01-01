//! Файли .rd для контролерів Ruida.
//!
//! Файл — потік команд із перемішаними байтами. `RdFile` розплутує його, `Command` — одна команда,
//! `Job` — погляд для людини (шари й рухи в мм), `write` робить файл із завдання ядра, `compare` звіряє два файли.
//!
//! Формат відкрито не описано. Значення полів звірено з файлами RDWorks 2016–2017 років; те, що відоме лише
//! з назв у MeerK40t (MIT, meerk40t/ruida/rdjob.py), позначено словами «зразком не підтверджено».
pub mod codec;
mod compare;
pub mod en;
pub mod name;
mod read;
mod write;

pub use compare::{Comparison, Difference, compare};
pub use read::{Command, Commands, Job, Layer, Move, Params, Power, RdFile, Step, assemble, detect_magic};
pub use write::{Options, write};
