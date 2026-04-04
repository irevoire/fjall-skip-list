use fiole::{
    codec::{Encode, RoaringBitmapCodec, Unspecified, U32, U8},
    Keyspace, Wtxn,
};
use fjall::Slice;
use rand::RngExt;
use roaring::RoaringBitmap;
use std::{borrow::Cow, convert::Infallible};

struct Key {
    level: u8,
    value: Vec<u8>,
}

enum KeyCodec {}

impl Encode for KeyCodec {
    type Item = Key;
    type Error = ();

    fn encode(item: &Self::Item) -> Result<Slice, Self::Error> {
        let mut buf = Vec::new();
        buf.push(item.level);

        Ok(buf.into())
    }
}

pub struct DocId(u32);
type DocIdCodec = U32<fiole::byteorder::BE>;

pub struct SkipList {
    ks: Keyspace<KeyCodec, RoaringBitmapCodec>,
}

impl SkipList {
    pub fn new(ks: Keyspace<Unspecified, Unspecified>) -> Self {
        Self {
            ks: ks.remap_types(),
        }
    }

    pub fn insert(
        &self,
        wtxn: &mut Wtxn,
        docid: u32,
        values: Vec<Vec<u8>>,
    ) -> Result<(), fiole::Error<Infallible, Infallible>> {
        for value in values {
            self.insert_at_level(wtxn, 0, docid, value)
        }
        Ok(())
    }

    fn insert_at_level(&self, wtxn: &mut Wtxn, level: u8, docid: u32, value: Vec<u8>) {
        let mut rng = rand::rng();

        self.ks
            .insert(
                wtxn,
                &Key {
                    level,
                    value: value.to_vec(),
                },
                &RoaringBitmap::from_iter([docid]),
            )
            .unwrap();

        if rng.random_bool(0.5) {
            self.insert_at_level(wtxn, level + 1, docid, value);
        }
    }
}

#[cfg(test)]
mod test {
    use fjall::KeyspaceCreateOptions;
    use tempfile::TempDir;

    use crate::SkipList;

    struct TestDb {
        db: fiole::Database,
        sl: SkipList,
        dir: TempDir,
    }

    fn create() -> TestDb {
        let dir = tempfile::tempdir().unwrap();
        let db = fiole::Database::builder(dir.path()).unwrap();
        let ks = db
            .keyspace("skip list", KeyspaceCreateOptions::default)
            .unwrap();
        let sl = SkipList::new(ks);
        TestDb { db, sl, dir }
    }

    #[test]
    fn insert() {
        let db = 12;
    }
}
