use std::fmt::Display;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde::de::DeserializeOwned;

const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub trait Endpoint {
    type Response: DeserializeOwned;

    const METHOD: Method;

    fn path(&self) -> String;

    fn params(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }
}

pub fn segment(value: &impl Display) -> String {
    utf8_percent_encode(&value.to_string(), SEGMENT).to_string()
}
