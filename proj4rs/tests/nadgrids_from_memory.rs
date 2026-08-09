//!
//! Register an NTv2 grid held in memory, without touching the filesystem.
//!
//! This is the path a wasm host takes: no file finder, just bytes wrapped in a Cursor.
//!
use approx::assert_abs_diff_eq;
use proj4rs::nadgrids::{catalog, files, Catalog};
use proj4rs::{errors, proj::Proj, transform::transform};
use std::io::Cursor;

const GRID_NAME: &str = "proj4rs-test-memory.gsb";

const SOUTH_DEGREES: f64 = 0.0;
const NORTH_DEGREES: f64 = 4.0;
/// NTv2 header longitudes are positive west, so east is the smaller value.
const EAST_POSITIVE_WEST_DEGREES: f64 = 0.0;
const WEST_POSITIVE_WEST_DEGREES: f64 = 4.0;
const INCREMENT_DEGREES: f64 = 1.0;
const LATITUDE_SHIFT_SECONDS: f32 = 3.0;
/// Positive west here too, so a positive value moves a point west.
const LONGITUDE_SHIFT_SECONDS: f32 = 2.0;

const SECOND_IN_DEGREES: f64 = 1.0 / 3600.0;

/// Build a valid single sub-grid NTv2 file applying a constant shift.
///
/// Layout per the NTv2 specification: an 11 record overview header, an 11 record
/// sub-grid header, then one 16 byte record per node. Records are 8 ASCII bytes of tag
/// followed by 8 bytes of value.
///
/// A constant shift keeps the expected output exact: bilinear interpolation of equal
/// corner values returns that value.
fn synthetic_ntv2() -> Vec<u8> {
    fn record(tag: &str, payload: &[u8]) -> Vec<u8> {
        let mut v = format!("{tag:<8}").into_bytes();
        v.extend_from_slice(payload);
        assert_eq!(v.len(), 16, "NTv2 records are 16 bytes");
        v
    }
    fn text(s: &str) -> Vec<u8> {
        format!("{s:<8}").into_bytes()
    }
    fn integer(v: i32) -> Vec<u8> {
        let mut b = v.to_le_bytes().to_vec();
        b.extend_from_slice(&[0; 4]);
        b
    }

    let mut bytes = Vec::new();
    // NUM_OREC carries 11, which is also how the reader detects endianness.
    bytes.extend(record("NUM_OREC", &integer(11)));
    bytes.extend(record("NUM_SREC", &integer(11)));
    bytes.extend(record("NUM_FILE", &integer(1)));
    bytes.extend(record("GS_TYPE", &text("SECONDS")));
    bytes.extend(record("VERSION", &text("NTv2.0")));
    bytes.extend(record("SYSTEM_F", &text("SRC")));
    bytes.extend(record("SYSTEM_T", &text("DST")));
    for (tag, value) in [
        ("MAJOR_F", 6_378_206.4f64),
        ("MINOR_F", 6_356_583.8),
        ("MAJOR_T", 6_378_137.0),
        ("MINOR_T", 6_356_752.314),
    ] {
        bytes.extend(record(tag, &value.to_le_bytes()));
    }

    let south = SOUTH_DEGREES * 3600.0;
    let north = NORTH_DEGREES * 3600.0;
    let east = EAST_POSITIVE_WEST_DEGREES * 3600.0;
    let west = WEST_POSITIVE_WEST_DEGREES * 3600.0;
    let increment = INCREMENT_DEGREES * 3600.0;

    // The same node counts the reader derives, so GS_COUNT agrees with the header box.
    let rows = (((north - south).abs() / increment + 0.5) + 1.0).floor() as usize;
    let columns = (((west - east).abs() / increment + 0.5) + 1.0).floor() as usize;
    let node_count = rows * columns;

    bytes.extend(record("SUB_NAME", &text("TESTGRID")));
    bytes.extend(record("PARENT", &text("NONE")));
    bytes.extend(record("CREATED", &text("01011990")));
    bytes.extend(record("UPDATED", &text("01011990")));
    bytes.extend(record("S_LAT", &south.to_le_bytes()));
    bytes.extend(record("N_LAT", &north.to_le_bytes()));
    bytes.extend(record("E_LONG", &east.to_le_bytes()));
    bytes.extend(record("W_LONG", &west.to_le_bytes()));
    bytes.extend(record("LAT_INC", &increment.to_le_bytes()));
    bytes.extend(record("LONG_INC", &increment.to_le_bytes()));
    bytes.extend(record("GS_COUNT", &integer(node_count as i32)));

    for _ in 0..node_count {
        bytes.extend_from_slice(&LATITUDE_SHIFT_SECONDS.to_le_bytes());
        bytes.extend_from_slice(&LONGITUDE_SHIFT_SECONDS.to_le_bytes());
        // Accuracy columns, unused by the interpolation.
        bytes.extend_from_slice(&0.0f32.to_le_bytes());
        bytes.extend_from_slice(&0.0f32.to_le_bytes());
    }
    bytes
}

#[test]
fn read_ntv2_from_a_cursor_into_a_local_catalog() {
    let catalog = Catalog::default();
    files::read(&catalog, GRID_NAME, &mut Cursor::new(synthetic_ntv2())).unwrap();

    let grids = catalog.find(GRID_NAME).unwrap().collect::<Vec<_>>();
    assert_eq!(grids.len(), 1);
    assert!(grids[0].is_root());
    assert_eq!(grids[0].num_rows(), 5);
    assert_eq!(grids[0].row_len(), 5);
    assert_eq!(grids[0].gs_count(), 25);
}

fn build_from_memory(catalog: &Catalog, key: &str) -> Result<(), errors::Error> {
    if key != GRID_NAME {
        return Err(errors::Error::GridFileNotFound(key.into()));
    }
    files::read(catalog, key, &mut Cursor::new(synthetic_ntv2()))
}

#[test]
fn transform_applies_a_grid_registered_from_memory() {
    catalog::set_builder(build_from_memory);

    let from = Proj::from_proj_string(&format!(
        "+proj=longlat +ellps=clrk66 +nadgrids={GRID_NAME}"
    ))
    .unwrap();
    let to = Proj::from_proj_string("+proj=longlat +datum=WGS84").unwrap();

    let mut point = ((-2.0f64).to_radians(), 2.0f64.to_radians(), 0.0f64);
    transform(&from, &to, &mut point).unwrap();

    // Latitude gains the shift, longitude loses it: the grid stores longitudes
    // positive west, so a positive value moves the point west.
    assert_abs_diff_eq!(
        point.1.to_degrees(),
        2.0 + f64::from(LATITUDE_SHIFT_SECONDS) * SECOND_IN_DEGREES,
        epsilon = 1.0e-12
    );
    assert_abs_diff_eq!(
        point.0.to_degrees(),
        -2.0 - f64::from(LONGITUDE_SHIFT_SECONDS) * SECOND_IN_DEGREES,
        epsilon = 1.0e-12
    );
}
