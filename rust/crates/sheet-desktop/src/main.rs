// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Minimal R3-S1 desktop binary skeleton establishing the 3-crate dependency direction.
//!
//! Full GPUI Kit UI, icons, and assets are out of scope for R3-S1 (deferred to R4).

fn main() {
    let _ = (
        std::any::type_name::<sheet_core::ByteSpan>(),
        std::any::type_name::<sheet_app::SaveCapability>(),
    );
}
