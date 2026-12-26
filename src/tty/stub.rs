// stub.rs

// Copyright (C) 2022-2026 The Nitrocli Developers
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path;

pub(crate) fn retrieve_tty() -> anyhow::Result<path::PathBuf> {
  Err(anyhow::anyhow!(
    "TTY retrieval is not supported on this platform"
  ))
}
