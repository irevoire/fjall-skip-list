use std::fmt;

use fiole::codec::{Decode, Encode};

pub enum Error<Codec: Encode + Decode> {
    CouldNotEncodeValue(<Codec as Encode>::Error),
    CouldNotDecodeValue(<Codec as Decode>::Error),
}

impl<Codec> fmt::Display for Error<Codec>
where
    Codec: Encode + Decode,
    <Codec as Encode>::Error: fmt::Display,
    <Codec as Decode>::Error: fmt::Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::CouldNotEncodeValue(error) => error.fmt(f),
            Error::CouldNotDecodeValue(error) => error.fmt(f),
        }
    }
}

impl<Codec> fmt::Debug for Error<Codec>
where
    Codec: Encode + Decode,
    <Codec as Encode>::Error: fmt::Debug,
    <Codec as Decode>::Error: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CouldNotEncodeValue(arg0) => {
                f.debug_tuple("CouldNotEncodeValue").field(arg0).finish()
            }
            Self::CouldNotDecodeValue(arg0) => {
                f.debug_tuple("CouldNotDecodeValue").field(arg0).finish()
            }
        }
    }
}

impl<Codec> std::error::Error for Error<Codec>
where
    Codec: Encode + Decode,
    <Codec as Encode>::Error: std::error::Error,
    <Codec as Decode>::Error: std::error::Error,
{
}
