use fiole::{
    codec::{Decode, Encode, RoaringBitmapCodec, Unspecified, U32, U8},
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
        buf.extend(&item.value);

        Ok(buf.into())
    }
}

impl Decode for KeyCodec {
    type Item = Key;
    type Error = ();

    fn decode(bytes: Slice) -> Result<Self::Item, Self::Error> {
        let level = bytes[0];

        Ok(Key {
            level,
            value: bytes[1..].to_vec(),
        })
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
    use fiole::Readable;
    use fjall::KeyspaceCreateOptions;
    use tempfile::TempDir;

    use crate::SkipList;

    struct TestDb {
        db: fiole::Database,
        sl: SkipList,
        dir: TempDir,
    }

    impl TestDb {
        fn create() -> TestDb {
            let dir = tempfile::tempdir().unwrap();
            let db = fiole::Database::builder(dir.path()).unwrap();
            let ks = db
                .keyspace("skip list", KeyspaceCreateOptions::default)
                .unwrap();
            let sl = SkipList::new(ks);
            TestDb { db, sl, dir }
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
                ret.push_str(&format!("\t- {:?}: {:?}\n", key.value, value));
            }

            ret
        }
    }

    #[test]
    fn insert() {
        let db = TestDb::create();
        let mut wtxn = db.db.write_tx().unwrap();
        db.sl.insert(&mut wtxn, 0, vec![vec![0]]).unwrap();
        db.sl.insert(&mut wtxn, 1, vec![vec![1]]).unwrap();
        insta::assert_snapshot!(db.display(&wtxn), @r"
        Level 0:
        	- [0]: RoaringBitmap<[0]>
        	- [1]: RoaringBitmap<[1]>
        Level 1:
        	- [1]: RoaringBitmap<[1]>
        Level 2:
        	- [1]: RoaringBitmap<[1]>
        Level 3:
        	- [1]: RoaringBitmap<[1]>
        ");
    }
}
