const HEADER_BYTES: usize = 0x2A8;
const POINTER_BYTES: usize = 8;
const LEVELS_OF_DETAIL: usize = 6;

const STRING: u8 = 6;
const ASSET: u8 = 7;
const ARRAY: u8 = 8;
const OFFSET: u8 = 9;

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Parts {
    pub surfaces: Vec<String>,
    pub shared: Vec<(&'static str, String)>,
}

impl Parts {
    fn share(&mut self, kind: &'static str, name: Option<String>) {
        if let Some(name) = name {
            let part = (kind, name);
            if !self.shared.contains(&part) {
                self.shared.push(part);
            }
        }
    }
}

pub fn parts(dump: &[u8]) -> Option<Parts> {
    let mut reader = Reader { bytes: dump };
    let mut parts = Parts::default();

    let header = reader.array(HEADER_BYTES)??;
    let small = |offset: usize| usize::from(header[offset]);
    let wide =
        |offset: usize| usize::from(u16::from_le_bytes([header[offset], header[offset + 1]]));
    let (bones, surfaces, physics_bones) = (small(8), small(10), small(13));
    let (composite_models, blend_weights, occlusion_volumes) = (small(514), wide(592), wide(632));

    reader.name(STRING)?;
    reader.array(4)?;
    for _ in 0..bones {
        reader.name(STRING)?;
    }
    for element_bytes in [1, 8, 12, 1, 32, 16, 16, 36, 28, 2, POINTER_BYTES] {
        reader.array(element_bytes)?;
    }
    for _ in 0..surfaces {
        parts.share("material", reader.name(ASSET)?);
    }
    for _ in 0..LEVELS_OF_DETAIL {
        parts.surfaces.extend(reader.name(ASSET)?);
    }
    parts.share("physpreset", reader.name(ASSET)?);
    parts.share("phys_collmap", reader.name(ASSET)?);
    reader.array(4)?;
    for _ in 0..blend_weights {
        reader.name(STRING)?;
    }
    reader.array(8)?;
    reader.array(0x28)?;
    for _ in 0..occlusion_volumes {
        parts.share("image", reader.name(ASSET)?);
    }
    reader.array(POINTER_BYTES)?;
    for _ in 0..composite_models {
        parts.share("xmodel", reader.name(ASSET)?);
    }
    parts.share("skeletonscript", reader.name(ASSET)?);
    reader.array(0x20)?;
    for _ in 0..physics_bones {
        parts.share("physpreset", reader.name(ASSET)?);
        parts.share("physconstraint", reader.name(ASSET)?);
        parts.share("phys_collmap", reader.name(ASSET)?);
    }
    reader.bytes.is_empty().then_some(parts)
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    fn exists(&mut self, kind: u8) -> Option<bool> {
        match self.take(1)?[0] {
            OFFSET => {
                self.take(8)?;
                Some(false)
            }
            found if found == kind => Some(self.take(1)?[0] == 1),
            _ => None,
        }
    }

    fn array(&mut self, element_bytes: usize) -> Option<Option<&'a [u8]>> {
        if !self.exists(ARRAY)? {
            return Some(None);
        }
        let count = u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize;
        self.take(count.checked_mul(element_bytes)?).map(Some)
    }

    fn name(&mut self, kind: u8) -> Option<Option<String>> {
        if !self.exists(kind)? {
            return Some(None);
        }
        let end = self.bytes.iter().position(|byte| *byte == 0)?;
        let name = std::str::from_utf8(self.take(end)?).ok()?.to_string();
        self.take(1)?;
        Some(Some(name))
    }
}
