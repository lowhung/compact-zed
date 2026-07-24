// This file is part of compact-zed.
// Copyright (C) 2025 Midnight Foundation
// SPDX-License-Identifier: Apache-2.0
// Licensed under the Apache License, Version 2.0 (the "License");
// You may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use zed_extension_api::{self as zed, LanguageServerId, Result};

const LANGUAGE_SERVER_EXECUTABLES: [&str; 2] = ["compact-lsp", "compact-language-server"];

struct CompactExtension;

impl CompactExtension {
    fn language_server_binary_path(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        LANGUAGE_SERVER_EXECUTABLES
            .iter()
            .find_map(|executable| worktree.which(executable))
            .ok_or_else(|| {
                "compact-lsp was not found in PATH; install compact-lsp 0.2.0 or configure \
                 lsp.compact.binary.path in Zed settings"
                    .to_string()
            })
    }
}

impl zed::Extension for CompactExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        Ok(zed::Command {
            command: self.language_server_binary_path(language_server_id, worktree)?,
            args: vec![],
            env: vec![],
        })
    }
}

zed::register_extension!(CompactExtension);
