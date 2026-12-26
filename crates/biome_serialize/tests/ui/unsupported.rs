use biome_serialize::Serializable;

#[derive(Serializable)]
struct Config {
    #[serde(serialize_with = "convert")]
    value: String,
}

#[derive(Serializable)]
#[serde(tag = "type")]
enum Operation {
    Pair(u32, u32),
}

#[derive(Serializable)]
enum Mixed {
    #[serde(untagged)]
    Number(u8),
}

#[derive(Serializable)]
struct InvalidFlag {
    #[serializable(skip = false)]
    value: u8,
}

#[derive(Serializable)]
#[serde(untagged = false)]
enum InvalidTag {
    Unit,
}

#[derive(Serializable)]
#[serializable(serde)]
#[serde(bound(serialize = "T: serde::Serialize"))]
struct CustomBound<T>(T);

fn main() {}
