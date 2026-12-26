//! The choices of the plugin's three menus. Hosts save them by position, so a variant never moves
//! and new ones go at the end.

use nice_plug::prelude::Enum;

/// Where the quantizer puts its levels: [`crusher::quantize::QuantizeMode`], as a parameter.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantizeMode {
    /// A level at zero, so silence stays silent.
    #[name = "Mid-tread"]
    MidTread,
    /// Levels between the steps, symmetric around zero.
    #[name = "Mid-rise"]
    MidRise,
}

impl From<QuantizeMode> for crusher::quantize::QuantizeMode {
    fn from(mode: QuantizeMode) -> Self {
        match mode {
            QuantizeMode::MidTread => Self::MidTread,
            QuantizeMode::MidRise => Self::MidRise,
        }
    }
}

/// How the reduced sample rate is set.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateMode {
    /// Hold each sample for a number of host samples.
    #[name = "Factor"]
    Factor,
    /// Hold samples at a target rate in hertz, whatever the host's rate.
    #[name = "Hz"]
    Hertz,
}

/// The dither added before the quantizer. There is no noise shaping: the noise stays white.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dither {
    #[name = "Off"]
    Off,
    /// Triangular, one step peak to peak each way.
    #[name = "TPDF"]
    Tpdf,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_positions_and_names_never_change() {
        assert_eq!(QuantizeMode::variants(), ["Mid-tread", "Mid-rise"]);
        assert_eq!(RateMode::variants(), ["Factor", "Hz"]);
        assert_eq!(Dither::variants(), ["Off", "TPDF"]);
        assert!(QuantizeMode::ids().is_none() && RateMode::ids().is_none() && Dither::ids().is_none());
        assert_eq!((QuantizeMode::MidTread.to_index(), QuantizeMode::MidRise.to_index()), (0, 1));
        assert_eq!((RateMode::Factor.to_index(), RateMode::Hertz.to_index()), (0, 1));
        assert_eq!((Dither::Off.to_index(), Dither::Tpdf.to_index()), (0, 1));
    }

    #[test]
    fn the_quantizer_gets_the_mode_the_menu_shows() {
        use crusher::quantize::QuantizeMode as Engine;
        assert_eq!(Engine::from(QuantizeMode::MidTread), Engine::MidTread);
        assert_eq!(Engine::from(QuantizeMode::MidRise), Engine::MidRise);
    }
}
