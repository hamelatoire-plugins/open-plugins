use nice_plug::prelude::*;
use open_fuzz::FuzzPlugin;

fn main() {
    nice_export_standalone::<FuzzPlugin>();
}
