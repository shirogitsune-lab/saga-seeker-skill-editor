// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Windows Desktop entry point for Saga & Seeker Character Sheet Editor Desktop (v3).

fn main() {
    #[cfg(not(target_family = "wasm"))]
    sheet_desktop::run_desktop();
}
