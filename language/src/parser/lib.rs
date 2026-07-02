/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
pub mod condition_parser;
pub mod converter;
pub mod converter_proto;
pub mod formatter;
pub mod parse_number;
pub mod proto_parser;
pub mod vsidl_parser;

use std::path::PathBuf;

/// A structured error type that carries span and file path information.
#[derive(Debug, Clone)]
pub struct DetailedError {
    pub message: String,
    pub file_path: Option<PathBuf>,
    pub span: Option<(usize, usize)>,
}

impl std::fmt::Display for DetailedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for DetailedError {}

#[derive(Debug, Clone)]
pub struct MultipleDetailedErrors(pub Vec<DetailedError>);

impl std::fmt::Display for MultipleDetailedErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for err in &self.0 {
            writeln!(f, "{}", err.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for MultipleDetailedErrors {}
