//! Dataset tests check catalogue vintage gaps and import of balanced synthetic accounts
//! through the public reader.
//! Authored offline examples and SHA-256 controls in tests/reference/datasets.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    DatasetFile, DatasetFrequency, DatasetKey, DatasetSpec, DatasetVariable, dataset, leontief,
};

const TABLE: &str = "key,vintage,sector,Agriculture,Manufacturing,final_demand,value_added,output,employment,CO2\nwiot,2009,Agriculture,3,1,6,5,10,8,1\nwiot,2009,Manufacturing,2,4,4,5,10,6,2\n";
const TABLE_PIN: &str = "23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574";

fn request(key: DatasetKey, vintage: &str, csv: &str, sha256: &str) -> DatasetSpec {
    DatasetSpec {
        key: Some(key),
        vintage: Some(vintage.into()),
        file: Some(DatasetFile {
            bytes: csv.as_bytes().to_vec(),
            sha256: sha256.into(),
            source: "Independent synthetic control".into(),
            licence: "Original example".into(),
            permitted_uses: "Testing and demonstration".into(),
            synthetic: true,
            variables: vec![],
        }),
    }
}

#[test]
fn catalogue_exposes_all_sources_and_vintage_gap() {
    let fit = dataset(&DatasetSpec::default()).unwrap();
    assert!(fit.data.is_none());
    assert_eq!(fit.catalogue.len(), 13);
    let release = [
        (DatasetKey::Ddcg, "2019", 9384, 2),
        (DatasetKey::Denmark, "1990", 55, 5),
        (DatasetKey::FredMd, "2026-01", 804, 114),
        (DatasetKey::FredQd, "2026-01", 268, 226),
        (DatasetKey::GnpHamilton, "1989", 135, 1),
        (DatasetKey::Grunfeld, "2001", 200, 3),
        (DatasetKey::MpShocks, "2023", 240, 8),
        (DatasetKey::Mpdta, "2021", 2500, 3),
        (DatasetKey::Mroz, "1976", 753, 22),
        (DatasetKey::Nile, "1978", 100, 1),
        (DatasetKey::Pwt, "10.01", 2660, 42),
        (DatasetKey::Stackloss, "1965", 21, 4),
        (DatasetKey::Wiot, "2009", 2, 7),
    ];
    for (e, expected) in fit.catalogue.iter().zip(release) {
        assert_eq!((e.key, e.vintage.as_str(), e.rows, e.columns), expected);
        assert!(!e.bundled);
        let digest = match e.key {
            DatasetKey::Nile => {
                Some("f4ce13193a3a7d6b0a5b63fea0e95d1be43e4d4493d8911190a62fbbe56de907")
            }
            DatasetKey::Stackloss => {
                Some("4507425f635b9c9ec520e9afd81eda616a7c9fbfcf0a82598a3282b41097c9cf")
            }
            _ => None,
        };
        assert_eq!(e.sha256.as_deref(), digest);
        assert!(e.url.starts_with("https://"));
        assert!(!e.licence.is_empty() && !e.permitted_uses.is_empty());
        if !e.variables.is_empty() {
            assert_eq!(e.variables.len(), e.columns);
        }
    }
    assert_eq!(fit.catalogue[2].frequency, DatasetFrequency::Monthly);
    assert_eq!(fit.catalogue[4].first_subperiod, Some(2));
    assert_eq!(fit.catalogue[10].entities, Some(38));
    assert!(fit.catalogue[10].gap.contains("2019"));
    assert!(fit.catalogue[10].licence.contains("CC BY 4.0"));
    assert_eq!(
        fit.catalogue[9].variables[0].unit,
        "100 million cubic metres"
    );
}

#[test]
fn balanced_synthetic_file_reaches_the_public_accounting_engine() {
    let fit = dataset(&request(DatasetKey::Wiot, "2009", TABLE, TABLE_PIN)).unwrap();
    assert_eq!(fit.catalogue.len(), 1);
    assert!(fit.catalogue[0].sha256.is_none());
    let data = fit.data.unwrap();
    assert!(data.synthetic);
    assert!(!data.reference_match);
    assert_eq!(data.sha256, TABLE_PIN);
    assert_eq!(data.axes[1], ["Manufacturing"]);
    assert_eq!(
        data.values[0],
        [
            Some(3.),
            Some(1.),
            Some(6.),
            Some(5.),
            Some(10.),
            Some(8.),
            Some(1.)
        ]
    );
    assert_eq!(data.variables[6].label, "CO2");
    assert_eq!(data.values[1][6], Some(2.));
    let accounts = leontief(&data.accounts.unwrap()).unwrap();
    assert_eq!(accounts.output, [10., 10.]);
    assert_eq!(accounts.value_added, [5., 5.]);
}

#[test]
fn absent_or_mismatched_editions_and_modified_bytes_fail() {
    let mut spec = request(DatasetKey::Wiot, "2009", TABLE, TABLE_PIN);
    spec.file.as_mut().unwrap().bytes.push(b' ');
    assert!(matches!(dataset(&spec),Err(Error::Validation(msg)) if msg.contains("SHA-256")));
    let mut spec = request(DatasetKey::Wiot, "2010", TABLE, TABLE_PIN);
    assert!(matches!(dataset(&spec),Err(Error::Validation(msg)) if msg.contains("vintage")));
    spec.vintage = None;
    assert!(matches!(dataset(&spec), Err(Error::Validation(_))));
    let mut spec = request(DatasetKey::Wiot, "2009", TABLE, TABLE_PIN);
    spec.file.as_mut().unwrap().licence.clear();
    assert!(matches!(dataset(&spec), Err(Error::Validation(_))));
    let pwt = DatasetSpec {
        key: Some(DatasetKey::Pwt),
        vintage: Some("11.0".into()),
        file: None,
    };
    assert!(matches!(dataset(&pwt), Err(Error::Validation(_))));
    assert!(serde_json::from_str::<DatasetSpec>(r#"{"key":"foreign"}"#).is_err());
}

#[test]
fn codebook_is_required_and_known_commercial_series_are_rejected() {
    let mut spec = request(DatasetKey::FredMd, "2026-01", TABLE, TABLE_PIN);
    assert!(
        matches!(dataset(&spec),Err(Error::Validation(msg)) if msg.contains("per selected series"))
    );
    spec.file.as_mut().unwrap().variables = vec![
        DatasetVariable {
            label: "S&P 500".into(),
            unit: "index".into(),
            transformation: "1".into(),
            agency: Some("FRB".into()),
        };
        114
    ];
    assert!(
        matches!(dataset(&spec),Err(Error::Validation(msg)) if msg.contains("eligible series"))
    );
}

#[test]
fn a_matching_digest_does_not_certify_labels_vintage_or_accounts() {
    for (before, after, pin) in [
        (
            "wiot,2009,Agriculture",
            "wiot,2008,Agriculture",
            "aee117d45183e4a198a1a26295e4709663c2eb6d6dfe85bb889478e5831abd1b",
        ),
        (
            "wiot,2009,Agriculture",
            "nile,2009,Agriculture",
            "ffd0af1e78dbcfd7e28b5832364ea96a1f1b29df6929b9d0575291c96556b1e6",
        ),
        (
            "CO2",
            "carbon",
            "a2bb22a8fedbd69168b652c23fd58c8fccbb1f688e2cafec41c6e5eed1c45581",
        ),
        (
            "10,6,2",
            "10,NaN,2",
            "5184faf5b6c9c7a6c19becf42a21ad030f93608bc798a3b160e1657fa5470e49",
        ),
        (
            "10,6,2",
            "10,6,",
            "0fc6f03879ba2e38375487dce8ef5e451cc0aa90964f87f3c626c08a16363df9",
        ),
        (
            "10,6,2",
            "11,6,2",
            "6e57d2763e554f111ce1388909cee04a7d27833a091b250f342fa90644b7e542",
        ),
        (
            "10,6,2",
            "10,6,-1",
            "48e148fb9e3e08bd1f59809eb62bfbae402ff572873a4d51348b34a52a247282",
        ),
        (
            "2009,Manufacturing",
            "2009,Agriculture",
            "946c4b2ee4cb7f927d8b816cb5244035cb6cae329ee91799d97aa22a1c1e1c97",
        ),
    ] {
        let bytes = TABLE.replace(before, after);
        assert!(
            matches!(dataset(&request(DatasetKey::Wiot,"2009",&bytes,pin)),Err(Error::Validation(msg)) if !msg.contains("SHA-256"))
        );
    }
}
const SHOCKS: &str = "key,vintage,period,ygap,infl,ffr,lpcom,rr,mp1,ad,bzk_ist\nmp_shocks,2023,1960Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1960Q2,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1960Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1960Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1961Q1,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1961Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1961Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1961Q4,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1962Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1962Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1962Q3,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1962Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1963Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1963Q2,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1963Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1963Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1964Q1,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1964Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1964Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1964Q4,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1965Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1965Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1965Q3,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1965Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1966Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1966Q2,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1966Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1966Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1967Q1,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1967Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1967Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1967Q4,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1968Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1968Q2,1,2,3,4,,0,5,6\nmp_shocks,2023,1968Q3,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1968Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1969Q1,1,2,3,4,,0,5,6\nmp_shocks,2023,1969Q2,1,2,3,4,,0,5,6\n\
mp_shocks,2023,1969Q3,1,2,3,4,,0,5,6\nmp_shocks,2023,1969Q4,1,2,3,4,,0,5,6\nmp_shocks,2023,1970Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1970Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1970Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1970Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1971Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1971Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1971Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1971Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1972Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1972Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1972Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1972Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1973Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1973Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1973Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1973Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1974Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1974Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1974Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1974Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1975Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1975Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1975Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1975Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1976Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1976Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1976Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1976Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1977Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1977Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1977Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1977Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1978Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1978Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1978Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1978Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1979Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1979Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1979Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1979Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1980Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1980Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1980Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1980Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1981Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1981Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1981Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1981Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1982Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1982Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1982Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1982Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1983Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1983Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1983Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1983Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1984Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1984Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1984Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1984Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1985Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1985Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1985Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1985Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1986Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1986Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1986Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1986Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1987Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1987Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1987Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1987Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1988Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1988Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1988Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1988Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1989Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1989Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1989Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1989Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1990Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1990Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1990Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1990Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1991Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1991Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1991Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1991Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1992Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1992Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1992Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1992Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1993Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1993Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1993Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1993Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1994Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1994Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1994Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1994Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1995Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1995Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1995Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1995Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1996Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1996Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1996Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1996Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1997Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1997Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1997Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1997Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1998Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1998Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,1998Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1998Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,1999Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,1999Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,1999Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,1999Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2000Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2000Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2000Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2000Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2001Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2001Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2001Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2001Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2002Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2002Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2002Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2002Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2003Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2003Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2003Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2003Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2004Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2004Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2004Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2004Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2005Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2005Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2005Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2005Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2006Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2006Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2006Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2006Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2007Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2007Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2007Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2007Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2008Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2008Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2008Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2008Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2009Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2009Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2009Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2009Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2010Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2010Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2010Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2010Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2011Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2011Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2011Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2011Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2012Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2012Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2012Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2012Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2013Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2013Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2013Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2013Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2014Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2014Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2014Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2014Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2015Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2015Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2015Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2015Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2016Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2016Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2016Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2016Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2017Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2017Q2,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2017Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2017Q4,1,2,3,4,7,0,5,6\nmp_shocks,2023,2018Q1,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2018Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2018Q3,1,2,3,4,7,0,5,6\nmp_shocks,2023,2018Q4,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2019Q1,1,2,3,4,7,0,5,6\nmp_shocks,2023,2019Q2,1,2,3,4,7,0,5,6\nmp_shocks,2023,2019Q3,1,2,3,4,7,0,5,6\n\
mp_shocks,2023,2019Q4,1,2,3,4,7,0,5,6\n";
const SHOCKS_PIN: &str = "fcbbb747529c303f57ddc960fbdf5af9a02c9f3aed8237a4fbed37c4d97d0da3";

#[test]
fn empty_shock_and_observed_zero_are_distinct_and_dates_are_checked() {
    let spec = request(DatasetKey::MpShocks, "2023", SHOCKS, SHOCKS_PIN);
    let data = dataset(&spec).unwrap().data.unwrap();
    assert_eq!(data.axes[0], ["1960Q1"]);
    assert_eq!(data.axes[239], ["2019Q4"]);
    assert_eq!(data.values[0][4], None);
    assert_eq!(data.values[0][5], Some(0.));
    assert_eq!(data.values[40][4], Some(7.));
    let repeated = SHOCKS.replace("1961Q1", "1960Q4");
    let bad = request(
        DatasetKey::MpShocks,
        "2023",
        &repeated,
        "7eefada22121b10446fde75856730586116cec3dd402cbbc5c24f51e64977dd7",
    );
    assert!(matches!(dataset(&bad),Err(Error::Validation(msg)) if msg.contains("calendar gap")));
}
const PANEL: &str = "key,vintage,entity,period,invest,value,capital\ngrunfeld,2001,A,1935,1,4,3\ngrunfeld,2001,A,1936,1,4,3\n\
grunfeld,2001,A,1937,1,4,3\ngrunfeld,2001,A,1938,1,4,3\ngrunfeld,2001,A,1939,1,4,3\n\
grunfeld,2001,A,1940,1,4,3\ngrunfeld,2001,A,1941,1,4,3\ngrunfeld,2001,A,1942,1,4,3\n\
grunfeld,2001,A,1943,1,4,3\ngrunfeld,2001,A,1944,1,4,3\ngrunfeld,2001,A,1945,1,4,3\n\
grunfeld,2001,A,1946,1,4,3\ngrunfeld,2001,A,1947,1,4,3\ngrunfeld,2001,A,1948,1,4,3\n\
grunfeld,2001,A,1949,1,4,3\ngrunfeld,2001,A,1950,1,4,3\ngrunfeld,2001,A,1951,1,4,3\n\
grunfeld,2001,A,1952,1,4,3\ngrunfeld,2001,A,1953,1,4,3\ngrunfeld,2001,A,1954,1,4,3\n\
grunfeld,2001,B,1935,1,4,3\ngrunfeld,2001,B,1936,1,4,3\ngrunfeld,2001,B,1937,1,4,3\n\
grunfeld,2001,B,1938,1,4,3\ngrunfeld,2001,B,1939,1,4,3\ngrunfeld,2001,B,1940,1,4,3\n\
grunfeld,2001,B,1941,1,4,3\ngrunfeld,2001,B,1942,1,4,3\ngrunfeld,2001,B,1943,1,4,3\n\
grunfeld,2001,B,1944,1,4,3\ngrunfeld,2001,B,1945,1,4,3\ngrunfeld,2001,B,1946,1,4,3\n\
grunfeld,2001,B,1947,1,4,3\ngrunfeld,2001,B,1948,1,4,3\ngrunfeld,2001,B,1949,1,4,3\n\
grunfeld,2001,B,1950,1,4,3\ngrunfeld,2001,B,1951,1,4,3\ngrunfeld,2001,B,1952,1,4,3\n\
grunfeld,2001,B,1953,1,4,3\ngrunfeld,2001,B,1954,1,4,3\ngrunfeld,2001,C,1935,1,4,3\n\
grunfeld,2001,C,1936,1,4,3\ngrunfeld,2001,C,1937,1,4,3\ngrunfeld,2001,C,1938,1,4,3\n\
grunfeld,2001,C,1939,1,4,3\ngrunfeld,2001,C,1940,1,4,3\ngrunfeld,2001,C,1941,1,4,3\n\
grunfeld,2001,C,1942,1,4,3\ngrunfeld,2001,C,1943,1,4,3\ngrunfeld,2001,C,1944,1,4,3\n\
grunfeld,2001,C,1945,1,4,3\ngrunfeld,2001,C,1946,1,4,3\ngrunfeld,2001,C,1947,1,4,3\n\
grunfeld,2001,C,1948,1,4,3\ngrunfeld,2001,C,1949,1,4,3\ngrunfeld,2001,C,1950,1,4,3\n\
grunfeld,2001,C,1951,1,4,3\ngrunfeld,2001,C,1952,1,4,3\ngrunfeld,2001,C,1953,1,4,3\n\
grunfeld,2001,C,1954,1,4,3\ngrunfeld,2001,D,1935,1,4,3\ngrunfeld,2001,D,1936,1,4,3\n\
grunfeld,2001,D,1937,1,4,3\ngrunfeld,2001,D,1938,1,4,3\ngrunfeld,2001,D,1939,1,4,3\n\
grunfeld,2001,D,1940,1,4,3\ngrunfeld,2001,D,1941,1,4,3\ngrunfeld,2001,D,1942,1,4,3\n\
grunfeld,2001,D,1943,1,4,3\ngrunfeld,2001,D,1944,1,4,3\ngrunfeld,2001,D,1945,1,4,3\n\
grunfeld,2001,D,1946,1,4,3\ngrunfeld,2001,D,1947,1,4,3\ngrunfeld,2001,D,1948,1,4,3\n\
grunfeld,2001,D,1949,1,4,3\ngrunfeld,2001,D,1950,1,4,3\ngrunfeld,2001,D,1951,1,4,3\n\
grunfeld,2001,D,1952,1,4,3\ngrunfeld,2001,D,1953,1,4,3\ngrunfeld,2001,D,1954,1,4,3\n\
grunfeld,2001,E,1935,1,4,3\ngrunfeld,2001,E,1936,1,4,3\ngrunfeld,2001,E,1937,1,4,3\n\
grunfeld,2001,E,1938,1,4,3\ngrunfeld,2001,E,1939,1,4,3\ngrunfeld,2001,E,1940,1,4,3\n\
grunfeld,2001,E,1941,1,4,3\ngrunfeld,2001,E,1942,1,4,3\ngrunfeld,2001,E,1943,1,4,3\n\
grunfeld,2001,E,1944,1,4,3\ngrunfeld,2001,E,1945,1,4,3\ngrunfeld,2001,E,1946,1,4,3\n\
grunfeld,2001,E,1947,1,4,3\ngrunfeld,2001,E,1948,1,4,3\ngrunfeld,2001,E,1949,1,4,3\n\
grunfeld,2001,E,1950,1,4,3\ngrunfeld,2001,E,1951,1,4,3\ngrunfeld,2001,E,1952,1,4,3\n\
grunfeld,2001,E,1953,1,4,3\ngrunfeld,2001,E,1954,1,4,3\ngrunfeld,2001,F,1935,1,4,3\n\
grunfeld,2001,F,1936,1,4,3\ngrunfeld,2001,F,1937,1,4,3\ngrunfeld,2001,F,1938,1,4,3\n\
grunfeld,2001,F,1939,1,4,3\ngrunfeld,2001,F,1940,1,4,3\ngrunfeld,2001,F,1941,1,4,3\n\
grunfeld,2001,F,1942,1,4,3\ngrunfeld,2001,F,1943,1,4,3\ngrunfeld,2001,F,1944,1,4,3\n\
grunfeld,2001,F,1945,1,4,3\ngrunfeld,2001,F,1946,1,4,3\ngrunfeld,2001,F,1947,1,4,3\n\
grunfeld,2001,F,1948,1,4,3\ngrunfeld,2001,F,1949,1,4,3\ngrunfeld,2001,F,1950,1,4,3\n\
grunfeld,2001,F,1951,1,4,3\ngrunfeld,2001,F,1952,1,4,3\ngrunfeld,2001,F,1953,1,4,3\n\
grunfeld,2001,F,1954,1,4,3\ngrunfeld,2001,G,1935,1,4,3\ngrunfeld,2001,G,1936,1,4,3\n\
grunfeld,2001,G,1937,1,4,3\ngrunfeld,2001,G,1938,1,4,3\ngrunfeld,2001,G,1939,1,4,3\n\
grunfeld,2001,G,1940,1,4,3\ngrunfeld,2001,G,1941,1,4,3\ngrunfeld,2001,G,1942,1,4,3\n\
grunfeld,2001,G,1943,1,4,3\ngrunfeld,2001,G,1944,1,4,3\ngrunfeld,2001,G,1945,1,4,3\n\
grunfeld,2001,G,1946,1,4,3\ngrunfeld,2001,G,1947,1,4,3\ngrunfeld,2001,G,1948,1,4,3\n\
grunfeld,2001,G,1949,1,4,3\ngrunfeld,2001,G,1950,1,4,3\ngrunfeld,2001,G,1951,1,4,3\n\
grunfeld,2001,G,1952,1,4,3\ngrunfeld,2001,G,1953,1,4,3\ngrunfeld,2001,G,1954,1,4,3\n\
grunfeld,2001,H,1935,1,4,3\ngrunfeld,2001,H,1936,1,4,3\ngrunfeld,2001,H,1937,1,4,3\n\
grunfeld,2001,H,1938,1,4,3\ngrunfeld,2001,H,1939,1,4,3\ngrunfeld,2001,H,1940,1,4,3\n\
grunfeld,2001,H,1941,1,4,3\ngrunfeld,2001,H,1942,1,4,3\ngrunfeld,2001,H,1943,1,4,3\n\
grunfeld,2001,H,1944,1,4,3\ngrunfeld,2001,H,1945,1,4,3\ngrunfeld,2001,H,1946,1,4,3\n\
grunfeld,2001,H,1947,1,4,3\ngrunfeld,2001,H,1948,1,4,3\ngrunfeld,2001,H,1949,1,4,3\n\
grunfeld,2001,H,1950,1,4,3\ngrunfeld,2001,H,1951,1,4,3\ngrunfeld,2001,H,1952,1,4,3\n\
grunfeld,2001,H,1953,1,4,3\ngrunfeld,2001,H,1954,1,4,3\ngrunfeld,2001,I,1935,1,4,3\n\
grunfeld,2001,I,1936,1,4,3\ngrunfeld,2001,I,1937,1,4,3\ngrunfeld,2001,I,1938,1,4,3\n\
grunfeld,2001,I,1939,1,4,3\ngrunfeld,2001,I,1940,1,4,3\ngrunfeld,2001,I,1941,1,4,3\n\
grunfeld,2001,I,1942,1,4,3\ngrunfeld,2001,I,1943,1,4,3\ngrunfeld,2001,I,1944,1,4,3\n\
grunfeld,2001,I,1945,1,4,3\ngrunfeld,2001,I,1946,1,4,3\ngrunfeld,2001,I,1947,1,4,3\n\
grunfeld,2001,I,1948,1,4,3\ngrunfeld,2001,I,1949,1,4,3\ngrunfeld,2001,I,1950,1,4,3\n\
grunfeld,2001,I,1951,1,4,3\ngrunfeld,2001,I,1952,1,4,3\ngrunfeld,2001,I,1953,1,4,3\n\
grunfeld,2001,I,1954,1,4,3\ngrunfeld,2001,J,1935,1,4,3\ngrunfeld,2001,J,1936,1,4,3\n\
grunfeld,2001,J,1937,1,4,3\ngrunfeld,2001,J,1938,1,4,3\ngrunfeld,2001,J,1939,1,4,3\n\
grunfeld,2001,J,1940,1,4,3\ngrunfeld,2001,J,1941,1,4,3\ngrunfeld,2001,J,1942,1,4,3\n\
grunfeld,2001,J,1943,1,4,3\ngrunfeld,2001,J,1944,1,4,3\ngrunfeld,2001,J,1945,1,4,3\n\
grunfeld,2001,J,1946,1,4,3\ngrunfeld,2001,J,1947,1,4,3\ngrunfeld,2001,J,1948,1,4,3\n\
grunfeld,2001,J,1949,1,4,3\ngrunfeld,2001,J,1950,1,4,3\ngrunfeld,2001,J,1951,1,4,3\n\
grunfeld,2001,J,1952,1,4,3\ngrunfeld,2001,J,1953,1,4,3\ngrunfeld,2001,J,1954,1,4,3\n";
const PANEL_PIN: &str = "a01535b1f50143a0cc0fd6fa9a6813ebefb759809991a785ca06044fb8c99a6b";

#[test]
fn entity_blocks_are_distinct_and_balanced() {
    let data = dataset(&request(DatasetKey::Grunfeld, "2001", PANEL, PANEL_PIN))
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.axes[0], ["A", "1935"]);
    assert_eq!(data.axes[19], ["A", "1954"]);
    assert_eq!(data.axes[20], ["B", "1935"]);
    assert_eq!(data.axes[199], ["J", "1954"]);
    let repeated = PANEL.replace(",B,", ",A,");
    let bad = request(
        DatasetKey::Grunfeld,
        "2001",
        &repeated,
        "60031d1ff16c832d228be78b206c6185db8f6137711cf6d3b50ae5fcfdc34bf0",
    );
    assert!(matches!(dataset(&bad),Err(Error::Validation(msg)) if msg.contains("panel entity")));
}
const PLANT: &str = "key,vintage,id,Air.Flow,Water.Temp,Acid.Conc.,stack.loss\r\nstackloss,1965,r1,30,12,66,4\r\nstackloss,1965,r2,30,12,66,4\r\n\
stackloss,1965,r3,30,12,66,4\r\nstackloss,1965,r4,30,12,66,4\r\nstackloss,1965,r5,30,12,66,4\r\n\
stackloss,1965,r6,30,12,66,4\r\nstackloss,1965,r7,30,12,66,4\r\nstackloss,1965,r8,30,12,66,4\r\n\
stackloss,1965,r9,30,12,66,4\r\nstackloss,1965,r10,30,12,66,4\r\nstackloss,1965,r11,30,12,66,4\r\n\
stackloss,1965,r12,30,12,66,4\r\nstackloss,1965,r13,30,12,66,4\r\nstackloss,1965,r14,30,12,66,4\r\n\
stackloss,1965,r15,30,12,66,4\r\nstackloss,1965,r16,30,12,66,4\r\nstackloss,1965,r17,30,12,66,4\r\n\
stackloss,1965,r18,30,12,66,4\r\nstackloss,1965,r19,30,12,66,4\r\nstackloss,1965,r20,30,12,66,4\r\n\
stackloss,1965,r21,30,12,66,4\r\n";
const PLANT_PIN: &str = "00b0c2be4a06b4a78671d47c13f3383d0987e3e95010d34b74ddf11fac078b4b";

#[test]
fn unique_cross_section_ids_and_crlf_are_preserved() {
    let data = dataset(&request(DatasetKey::Stackloss, "1965", PLANT, PLANT_PIN))
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.axes[20], ["r21"]);
    assert!(!data.reference_match);
    assert_eq!(data.values[20], [Some(30.), Some(12.), Some(66.), Some(4.)]);
    let repeated = PLANT.replace("r21,", "r20,");
    let bad = request(
        DatasetKey::Stackloss,
        "1965",
        &repeated,
        "6afe218dedacd3e72c91629979b64b08b5879032b7f13cdc798cd8fc965e9593",
    );
    assert!(
        matches!(dataset(&bad),Err(Error::Validation(msg)) if msg.contains("duplicate observation"))
    );
}
