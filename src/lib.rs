use fiole::{
    codec::{Decode, Encode, RoaringBitmapCodec, Unspecified},
    Keyspace, Wtxn,
};
use rand::RngExt;
use roaring::RoaringBitmap;
use std::marker::PhantomData;

mod key;

mod error;
pub use error::Error;

use crate::key::{Key, KeyCodec};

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
