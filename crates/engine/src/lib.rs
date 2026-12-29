//! SkyShot's engine: everything except the window you see.

pub mod action;
pub mod agent;
mod dates;
pub mod apps;
pub mod capture;
pub mod chatgpt;
pub mod config;
pub mod eyes;
pub mod gate;
pub mod hands;
pub mod hooks;
pub mod local;
pub mod provider;
pub mod reflex;
pub mod safety;
pub mod sys;
pub mod unfinished;
pub mod voice;
pub mod win;

pub use agent::{Engine, Event};
pub use config::Config;
