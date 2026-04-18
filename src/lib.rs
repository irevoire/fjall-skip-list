use fiole::{
    codec::{
        Bytes, ComposeCodec, Decode, DecodingVec, Encode, EncodingVec, Fresh, RoaringBitmapCodec,
        Unspecified, U8,
    },
    Keyspace, Wtxn,
};
use rand::RngExt;
use roaring::RoaringBitmap;
use std::fmt;
use std::{convert::Infallible, marker::PhantomData};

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

struct Key<Value> {
    level: u8,
    value: fjall::Slice,
    marker: PhantomData<Value>,
}

struct KeyCodec<Value>(PhantomData<Value>);

impl<Value> Encode for KeyCodec<Value> {
    type Item = Key<Value>;
    type Error = Infallible;

    fn encode(
        encoding: EncodingVec<Fresh>,
        item: &Self::Item,
    ) -> Result<EncodingVec<Fresh>, Self::Error> {
        let Self::Item {
            level,
            value,
            marker: _,
        } = item;
        let Ok(encoding) = U8::encode(encoding, &level);
        Bytes::encode(encoding, &value)
    }
}

impl<Value> Decode for KeyCodec<Value> {
    type Item = Key<Value>;
    type Error = <U8 as Decode>::Error;

    fn decode(bytes: &mut DecodingVec) -> Result<Self::Item, Self::Error> {
        let (level, value) =
            ComposeCodec::<(U8, Bytes)>::decode(bytes).map_err(|err| err.unwrap_C1())?;
        Ok(Key {
            level,
            value: value.into(),
            marker: PhantomData,
        })
    }
}

pub struct SkipList<Value: Encode + Decode> {
    ks: Keyspace<KeyCodec<Value>, RoaringBitmapCodec>,
}

impl<Value: Encode + Decode> SkipList<Value> {
    pub fn new(ks: Keyspace<Unspecified, Unspecified>) -> Self {
        Self {
            ks: ks.remap_types(),
        }
    }

    pub fn insert<'a>(
        &self,
        wtxn: &mut Wtxn,
        docid: u32,
        values: impl IntoIterator<Item = &'a <Value as Encode>::Item>,
    ) -> Result<(), Error<Value>>
    where
        <Value as Encode>::Item: 'a,
    {
        for value in values {
            self.insert_at_level(wtxn, 0, docid, value)?;
        }
        Ok(())
    }

    fn insert_at_level<'a>(
        &self,
        wtxn: &mut Wtxn,
        level: u8,
        docid: u32,
        value: &'a <Value as Encode>::Item,
    ) -> Result<(), Error<Value>> {
        let mut rng = rand::rng();

        self.ks
            .insert(
                wtxn,
                &Key {
                    level,
                    value: Value::encode_alloc(value)
                        .map_err(Error::CouldNotEncodeValue)?
                        .into_fjall_slice(),
                    marker: PhantomData,
                },
                &RoaringBitmap::from_iter([docid]),
            )
            .unwrap();

        if rng.random_bool(0.5) {
            self.insert_at_level(wtxn, level + 1, docid, value)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use std::fmt;

    use fiole::{
        byteorder::BE,
        codec::{Decode, Encode, U32},
        Readable,
    };
    use fjall::KeyspaceCreateOptions;
    use tempfile::TempDir;

    use crate::SkipList;

    struct TestDb<Value: Encode + Decode> {
        db: fiole::Database,
        sl: SkipList<Value>,
        _dir: TempDir,
    }

    impl<Value> TestDb<Value>
    where
        Value: Encode + Decode,
        <Value as Encode>::Item: fmt::Debug,
        <Value as Encode>::Error: std::error::Error,
        <Value as Decode>::Item: fmt::Debug,
        <Value as Decode>::Error: std::error::Error,
    {
        fn create() -> TestDb<Value> {
            let dir = tempfile::tempdir().unwrap();
            let db = fiole::Database::builder(dir.path()).unwrap();
            let ks = db
                .keyspace("skip list", KeyspaceCreateOptions::default)
                .unwrap();
            let sl = SkipList::new(ks);
            TestDb { db, sl, _dir: dir }
        }

        pub fn display(&self, rtxn: &impl Readable) -> String {
            let mut ret = String::new();
            let mut level = None;
            for guard in self.sl.ks.iter(rtxn) {
                let (key, value) = guard.into_inner().unwrap();
                if level.is_none() || level != Some(key.level) {
                    level = Some(key.level);
                    ret.push_str(&format!("Level {}:\n", key.level));
                }
                let decoded_key = Value::decode(&mut key.value.into()).unwrap();
                ret.push_str(&format!("\t- {:?}: {:?}\n", decoded_key, value));
            }

            ret
        }
    }

    #[test]
    fn insert() {
        let db = TestDb::<U32<BE>>::create();
        let mut wtxn = db.db.write_tx().unwrap();
        db.sl.insert(&mut wtxn, 0, [&0_u32]).unwrap();
        db.sl.insert(&mut wtxn, 1, [&1_u32]).unwrap();
        insta::assert_snapshot!(db.display(&wtxn), @r"
        Level 0:
        	- 0: RoaringBitmap<[0]>
        	- 1: RoaringBitmap<[1]>
        ");
    }
}
