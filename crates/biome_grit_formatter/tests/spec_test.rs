use biome_formatter_test::spec::SpecTestFile;
use biome_grit_formatter::GritFormatLanguage;
use biome_grit_parser::parse_grit;
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, test_directory: &str, _file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));

    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let options_file = Utf8Path::new(test_directory).join("options.json");
    assert!(
        !options_file.exists(),
        "Grit formatter specs use typed options and do not read {options_file}"
    );

    test_file.test_formatter(GritFormatLanguage::default(), |source| {
        parse_grit(source).into()
    });
}
