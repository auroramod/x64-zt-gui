const VERSION: u8 = 0xFE;
const HASH_SEED: u32 = 7;
const HASH_PRIME: u32 = 0x0100_0193;

pub fn asset_hash(name: &str) -> u32 {
    name.bytes().fold(HASH_SEED, |hash, byte| {
        hash.wrapping_mul(HASH_PRIME) ^ u32::from(byte)
    })
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ZoneEntry {
    pub name: String,
    pub assets: Vec<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pool {
    pub name: String,
    pub slot_size: u32,
    pub zone_sizes: Vec<u32>,
    pub zones: Vec<ZoneEntry>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AssetList {
    pub pools: Vec<Pool>,
    padding: Vec<u8>,
}

impl AssetList {
    pub fn parse(bytes: &[u8]) -> Option<AssetList> {
        let mut reader = Reader { bytes };
        if reader.byte()? != VERSION {
            return None;
        }
        let pools = (0..reader.number()?)
            .map(|_| reader.pool())
            .collect::<Option<Vec<Pool>>>()?;
        Some(AssetList {
            pools,
            padding: reader.bytes.to_vec(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![VERSION];
        push_number(&mut bytes, self.pools.len() as u32);
        for pool in &self.pools {
            push_text(&mut bytes, &pool.name);
            push_number(&mut bytes, pool.slot_size);
            push_number(&mut bytes, pool.zones.len() as u32);
            for size in &pool.zone_sizes {
                push_number(&mut bytes, *size);
            }
            for zone in &pool.zones {
                push_text(&mut bytes, &zone.name);
                bytes.push(zone.assets.len() as u8);
                for asset in &zone.assets {
                    push_number(&mut bytes, *asset);
                }
            }
        }
        bytes.extend_from_slice(&self.padding);
        bytes
    }

    pub fn zone_count(&self) -> usize {
        self.pools.iter().map(|pool| pool.zones.len()).sum()
    }

    pub fn has_zone(&self, name: &str) -> bool {
        self.pools
            .iter()
            .flat_map(|pool| &pool.zones)
            .any(|zone| zone.name == name)
    }

    pub fn add(&mut self, pool: &str, zone: ZoneEntry, size: u32) -> bool {
        let Some(pool) = self.pools.iter_mut().find(|entry| entry.name == pool) else {
            return false;
        };
        let position = pool.zone_sizes.partition_point(|other| *other >= size);
        pool.zone_sizes.insert(position, size);
        pool.slot_size = pool.slot_size.max(size);
        pool.zones.push(zone);
        true
    }
}

fn push_number(bytes: &mut Vec<u8>, number: u32) {
    bytes.extend_from_slice(&number.to_le_bytes());
}

fn push_text(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(text.as_bytes());
    bytes.push(0);
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*byte)
    }

    fn number(&mut self) -> Option<u32> {
        let (number, rest) = self.bytes.split_first_chunk()?;
        self.bytes = rest;
        Some(u32::from_le_bytes(*number))
    }

    fn numbers(&mut self, count: usize) -> Option<Vec<u32>> {
        (0..count).map(|_| self.number()).collect()
    }

    fn text(&mut self) -> Option<String> {
        let end = self.bytes.iter().position(|byte| *byte == 0)?;
        let text = std::str::from_utf8(&self.bytes[..end]).ok()?.to_string();
        self.bytes = &self.bytes[end + 1..];
        Some(text)
    }

    fn pool(&mut self) -> Option<Pool> {
        let name = self.text()?;
        let slot_size = self.number()?;
        let count = self.number()? as usize;
        let zone_sizes = self.numbers(count)?;
        let zones = (0..count)
            .map(|_| {
                let name = self.text()?;
                let assets = usize::from(self.byte()?);
                let assets = self.numbers(assets)?;
                Some(ZoneEntry { name, assets })
            })
            .collect::<Option<Vec<ZoneEntry>>>()?;
        Some(Pool {
            name,
            slot_size,
            zone_sizes,
            zones,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> AssetList {
        AssetList {
            pools: vec![Pool {
                name: "mp_viewweap".into(),
                slot_size: 0x3000,
                zone_sizes: vec![0x3000, 0x1000],
                zones: vec![
                    ZoneEntry {
                        name: "mp_vm_a_tr".into(),
                        assets: vec![1, 2],
                    },
                    ZoneEntry {
                        name: "mp_vm_b_tr".into(),
                        assets: vec![3],
                    },
                ],
            }],
            padding: vec![0xFF],
        }
    }

    #[test]
    fn hash_matches_the_stock_list() {
        assert_eq!(asset_hash("wpn_h1_asl_ak47_vm_camo"), 0x0285_CF06);
        assert_eq!(asset_hash("wpn_h1_pst_de50_lv55_vm_camo"), 0x6348_DF15);
    }

    #[test]
    fn list_survives_a_round_trip() {
        let bytes = list().to_bytes();
        assert_eq!(AssetList::parse(&bytes), Some(list()));
    }

    #[test]
    fn cut_list_is_rejected() {
        let bytes = list().to_bytes();
        assert_eq!(AssetList::parse(&bytes[..bytes.len() - 4]), None);
        assert_eq!(AssetList::parse(&[]), None);
    }

    #[test]
    fn added_zone_keeps_sizes_sorted_and_raises_the_slot() {
        let mut list = list();
        let zone = |name: &str| ZoneEntry {
            name: name.into(),
            assets: vec![9],
        };
        assert!(list.add("mp_viewweap", zone("mp_vm_c_tr"), 0x2000));
        assert_eq!(list.pools[0].zone_sizes, [0x3000, 0x2000, 0x1000]);
        assert_eq!(list.pools[0].slot_size, 0x3000);
        assert!(list.add("mp_viewweap", zone("mp_vm_d_tr"), 0x5000));
        assert_eq!(list.pools[0].slot_size, 0x5000);
        assert!(list.has_zone("mp_vm_d_tr"));
        assert!(!list.add("mp_worldweap", zone("mp_wm_c_tr"), 0x1000));
    }
}
