//! Box-code-specific Simos 18 / 18.10 target definitions.
//!
//! Each submodule isolates flash partitions, verified caves, RAM variables, and
//! hook sites for a specific ECU software family so patch logic stays portable.

pub mod ga05;
pub mod s50;
