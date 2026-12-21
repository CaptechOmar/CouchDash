//! CouchDash: a native webOS dashboard and remote for SABnzbd, Radarr, Sonarr and Seerr.
//!
//! Layers (dependencies point downwards only):
//! - `ui`: screens, focus navigation and layout. Talks to `domain::Services`, never to HTTP.
//! - `domain`: what the app does with each service (connection tests, queues, libraries).
//! - `graphics`: GLES2 drawing, text and image atlases.
//! - `core`: settings model and the HTTP client.
//! - `adapters`: the platform edge (settings storage, TV paths).

pub mod adapters;
pub mod core;
pub mod domain;
pub mod graphics;
pub mod ui;
