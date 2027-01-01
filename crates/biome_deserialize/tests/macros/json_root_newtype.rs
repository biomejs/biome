use biome_deserialize_macros::Deserializable;

#[derive(Deserializable)]
#[deserializable(json_root)]
struct TestStruct(bool);

fn main() {}
