//! The converter's units, after Yogi Calc, the Nepali ones among them.
use std::f64::consts::PI;

pub struct Unit {
    pub name: &'static str,
    pub sym: &'static str,
    /// In the category's base unit; negative: the base is -size / value (litres per 100 km).
    size: f64,
    /// Added before scaling (temperatures).
    zero: f64,
}

pub struct Category {
    pub name: &'static str,
    pub units: &'static [Unit],
    pub note: &'static str,
}

const fn u(name: &'static str, sym: &'static str, size: f64) -> Unit {
    Unit { name, sym, size, zero: 0.0 }
}

const SQFT: f64 = 0.09290304;

pub static ALL: [Category; 17] = [
    Category { name: "Length", note: "", units: &[
        u("Millimetre", "mm", 1e-3), u("Centimetre", "cm", 1e-2), u("Metre", "m", 1.0), u("Kilometre", "km", 1e3), u("Inch", "in", 0.0254),
        u("Foot", "ft", 0.3048), u("Yard", "yd", 0.9144), u("Mile", "mi", 1609.344), u("Nautical mile", "nmi", 1852.0), u("Micrometre", "µm", 1e-6),
        u("Nanometre", "nm", 1e-9), u("Haat (हात)", "haat", 0.4572), u("Kos (कोस, approx.)", "kos", 3218.688),
        u("Astronomical unit", "AU", 1.495978707e11),
        u("Light-year", "ly", 9.4607304725808e15),
    ] },
    Category { name: "Area", note: "Hill system: 1 ropani = 16 aana = 64 paisa = 256 daam. Terai: 1 bigha = 20 kattha = 400 dhur.", units: &[
        u("Square metre", "m²", 1.0), u("Square foot", "ft²", SQFT), u("Ropani (रोपनी)", "ropani", 5476.0 * SQFT),
        u("Aana (आना)", "aana", 342.25 * SQFT), u("Paisa (पैसा)", "paisa", 85.5625 * SQFT), u("Daam (दाम)", "daam", 21.390625 * SQFT),
        u("Bigha (बिघा)", "bigha", 72900.0 * SQFT), u("Kattha (कट्ठा)", "kattha", 3645.0 * SQFT), u("Dhur (धुर)", "dhur", 182.25 * SQFT),
        u("Square centimetre", "cm²", 1e-4), u("Square kilometre", "km²", 1e6), u("Hectare", "ha", 1e4), u("Acre", "ac", 4046.8564224),
        u("Square yard", "yd²", 0.83612736), u("Square inch", "in²", 6.4516e-4),
        u("Square mile", "mi²", 2589988.110336),
    ] },
    Category { name: "Weight", note: "1 tola = 100 lal = 11.664 g · 1 dharni = 3 ser = 12 pau", units: &[
        u("Kilogram", "kg", 1.0), u("Gram", "g", 1e-3), u("Milligram", "mg", 1e-6), u("Tonne", "t", 1000.0), u("Quintal", "q", 100.0),
        u("Tola (तोला)", "tola", 0.01166375), u("Lal (लाल)", "lal", 0.0001166375), u("Dharni (धार्नी)", "dharni", 2.3943),
        u("Ser (सेर)", "ser", 0.7981), u("Pau (पाउ)", "pau", 0.199525), u("Pound", "lb", 0.45359237), u("Ounce", "oz", 0.028349523125),
        u("Stone", "st", 6.35029318),
        u("Carat", "ct", 2e-4),
    ] },
    Category { name: "Volume", note: "1 muri = 20 pathi = 160 mana", units: &[
        u("Litre", "L", 1e-3), u("Millilitre", "mL", 1e-6), u("Cubic metre", "m³", 1.0), u("Cubic centimetre", "cm³", 1e-6),
        u("Mana (माना, approx.)", "mana", 0.568261e-3), u("Pathi (पाथी, approx.)", "pathi", 4.54609e-3),
        u("Muri (मुरी, approx.)", "muri", 90.9218e-3), u("US gallon", "gal", 3.785411784e-3), u("UK gallon", "UK gal", 4.54609e-3),
        u("Cubic foot", "ft³", 0.028316846592), u("Cubic inch", "in³", 1.6387064e-5), u("US cup", "cup", 2.365882365e-4),
        u("Tablespoon", "tbsp", 1.478676478125e-5), u("Teaspoon", "tsp", 4.92892159375e-6),
        u("US fluid ounce", "fl oz", 2.95735295625e-5),
    ] },
    Category { name: "Temperature", note: "", units: &[
        u("Celsius", "°C", 1.0), Unit { name: "Fahrenheit", sym: "°F", size: 5.0 / 9.0, zero: -32.0 },
        Unit { name: "Kelvin", sym: "K", size: 1.0, zero: -273.15 }, Unit { name: "Rankine", sym: "°R", size: 5.0 / 9.0, zero: -491.67 },
    ] },
    Category { name: "Speed", note: "", units: &[
        u("Kilometre/hour", "km/h", 1.0 / 3.6), u("Metre/second", "m/s", 1.0), u("Mile/hour", "mph", 0.44704), u("Knot", "kn", 1852.0 / 3600.0),
        u("Foot/second", "ft/s", 0.3048), u("Mach (sea level)", "Ma", 340.29),
        u("Speed of light", "c", 299792458.0),
    ] },
    Category { name: "Time", note: "", units: &[
        u("Second", "s", 1.0), u("Millisecond", "ms", 1e-3), u("Microsecond", "µs", 1e-6), u("Nanosecond", "ns", 1e-9), u("Minute", "min", 60.0),
        u("Hour", "h", 3600.0), u("Day", "d", 86400.0), u("Week", "wk", 604800.0), u("Month (average)", "mo", 2629800.0),
        u("Year (365.25 d)", "yr", 31557600.0),
        u("Decade", "dec", 315576000.0),
    ] },
    Category { name: "Flow", note: "", units: &[
        u("Cubic metre/second", "m³/s", 1.0), u("Litre/second", "L/s", 1e-3), u("Litre/minute", "L/min", 1e-3 / 60.0),
        u("Cubic metre/hour", "m³/h", 1.0 / 3600.0), u("Cusec (ft³/s)", "cfs", 0.028316846592), u("Million litres/day", "MLD", 1000.0 / 86400.0),
        u("US gallon/minute", "gpm", 6.30901964e-5),
        u("UK gallon/minute", "UK gpm", 7.57681667e-5),
    ] },
    Category { name: "Pressure", note: "", units: &[
        u("Pascal", "Pa", 1.0), u("Kilopascal", "kPa", 1e3), u("Megapascal", "MPa", 1e6), u("Bar", "bar", 1e5), u("Atmosphere", "atm", 101325.0),
        u("PSI", "psi", 6894.757293168), u("mm of mercury", "mmHg", 133.322387415), u("Metre of water", "mH₂O", 9806.65),
        u("Inch of mercury", "inHg", 3386.389),
        u("kgf/cm²", "kgf/cm²", 98066.5),
    ] },
    Category { name: "Energy", note: "", units: &[
        u("Joule", "J", 1.0), u("Kilojoule", "kJ", 1e3), u("Megajoule", "MJ", 1e6), u("Calorie", "cal", 4.184), u("Kilocalorie", "kcal", 4184.0),
        u("Watt-hour", "Wh", 3600.0), u("Kilowatt-hour (unit)", "kWh", 3.6e6), u("Megawatt-hour", "MWh", 3.6e9), u("BTU", "BTU", 1055.05585262),
        u("Electron-volt", "eV", 1.602176634e-19), u("Foot-pound", "ft·lbf", 1.3558179483),
        u("Tonne of TNT", "tTNT", 4.184e9),
    ] },
    Category { name: "Power", note: "", units: &[
        u("Watt", "W", 1.0), u("Kilowatt", "kW", 1e3), u("Megawatt", "MW", 1e6), u("Gigawatt", "GW", 1e9), u("Horsepower", "hp", 745.69987158),
        u("Metric horsepower", "PS", 735.49875), u("BTU/hour", "BTU/h", 0.29307107), u("Kilocalorie/hour", "kcal/h", 1.163),
        u("Ton of refrigeration", "TR", 3516.8528),
    ] },
    Category { name: "Force", note: "", units: &[
        u("Newton", "N", 1.0), u("Kilonewton", "kN", 1e3), u("Kilogram-force", "kgf", 9.80665), u("Tonne-force", "tf", 9806.65),
        u("Pound-force", "lbf", 4.4482216152605),
        u("Dyne", "dyn", 1e-5),
    ] },
    Category { name: "Density", note: "", units: &[
        u("kg/m³", "kg/m³", 1.0), u("g/cm³", "g/cm³", 1000.0), u("g/L", "g/L", 1.0), u("lb/ft³", "lb/ft³", 16.01846337),
        u("lb/US gal", "lb/gal", 119.826427),
    ] },
    Category { name: "Data", note: "", units: &[
        u("Bit", "b", 0.125), u("Byte", "B", 1.0), u("Kilobyte", "KB", 1e3), u("Megabyte", "MB", 1e6), u("Gigabyte", "GB", 1e9),
        u("Terabyte", "TB", 1e12), u("Kibibyte", "KiB", 1024.0), u("Mebibyte", "MiB", 1048576.0), u("Gibibyte", "GiB", 1073741824.0),
        u("Tebibyte", "TiB", 1099511627776.0),
        u("Megabit", "Mb", 1.25e5),
    ] },
    Category { name: "Angle", note: "", units: &[
        u("Degree", "°", PI / 180.0), u("Radian", "rad", 1.0), u("Gradian", "gon", PI / 200.0), u("Arc minute", "′", PI / 10800.0),
        u("Arc second", "″", PI / 648000.0),
        u("Revolution", "rev", 2.0 * PI),
    ] },
    Category { name: "Frequency", note: "", units: &[
        u("Hertz", "Hz", 1.0), u("Kilohertz", "kHz", 1e3), u("Megahertz", "MHz", 1e6), u("Gigahertz", "GHz", 1e9),
        u("Revolutions/minute", "rpm", 1.0 / 60.0),
        u("Radians/second", "rad/s", 1.0 / (2.0 * PI)),
    ] },
    Category { name: "Fuel use", note: "", units: &[
        u("Kilometre/litre", "km/L", 1.0), u("Litre/100 km", "L/100 km", -100.0), u("Miles/US gallon", "mpg", 0.425143707),
        u("Miles/UK gallon", "mpg UK", 0.354006189),
    ] },
];

pub fn convert(v: f64, from: &Unit, to: &Unit) -> f64 {
    let base = if from.size < 0.0 { -from.size / v } else { (v + from.zero) * from.size };
    if to.size < 0.0 { -to.size / base } else { base / to.size - to.zero }
}

/// An area the way land is measured in the hills: ropani-aana-paisa-daam.
pub fn ropani(m2: f64) -> Option<String> {
    let daam = m2 / (21.390625 * SQFT);
    if !(0.005..1e15).contains(&daam) {
        return None;
    }
    let daam = (daam * 100.0).round() / 100.0;
    let whole = daam.floor() as u64;
    let last = ((daam - (whole / 4 * 4) as f64) * 100.0).round() / 100.0;
    Some(format!("{}-{}-{}-{last} ropani-aana-paisa-daam", whole / 256, whole / 16 % 16, whole / 4 % 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(category: &str, v: f64, from: &str, to: &str) -> f64 {
        let c = ALL.iter().find(|c| c.name == category).unwrap();
        let unit = |s: &str| c.units.iter().find(|u| u.sym == s).unwrap();
        convert(v, unit(from), unit(to))
    }

    #[test]
    fn converts() {
        for (c, v, from, to, want) in [("Length", 1.0, "km", "m", 1000.0), ("Temperature", 100.0, "°C", "°F", 212.0), ("Temperature", 32.0, "°F", "K", 273.15),
            ("Area", 1.0, "ropani", "aana", 16.0), ("Area", 1.0, "bigha", "dhur", 400.0), ("Weight", 1.0, "dharni", "pau", 12.0), ("Fuel use", 20.0, "km/L", "L/100 km", 5.0),
            ("Fuel use", 5.0, "L/100 km", "km/L", 20.0), ("Angle", 180.0, "°", "rad", PI)] {
            let got = conv(c, v, from, to);
            assert!((got - want).abs() < 1e-9 * want, "{v} {from} = {want} {to}, got {got}");
        }
        for c in &ALL {
            for unit in c.units {
                let back = convert(convert(7.0, &c.units[0], unit), unit, &c.units[0]);
                assert!((back - 7.0).abs() < 1e-9, "{}", unit.name);
            }
        }
        assert_eq!(ropani(5476.0 * SQFT).as_deref(), Some("1-0-0-0 ropani-aana-paisa-daam"));
    }
}
