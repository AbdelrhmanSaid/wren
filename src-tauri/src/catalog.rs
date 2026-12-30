//! The speech models that can be downloaded, and the languages in each.
//!
//! Files come from the TinyASR repository at one fixed commit, so that a model always fits the copy of the library in
//! `vendor/`. `sha1` is git's own hash of the file, as the repository lists it.

pub const SOURCE: &str =
    "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models";

/// One file to download. It covers one or more languages.
pub struct Pack {
    pub id: &'static str,
    /// Size of the download.
    pub bytes: u64,
    pub sha1: &'static str,
    pub languages: &'static [Language],
}

pub struct Language {
    /// What the model calls it, in its usual variant.
    pub code: &'static str,
    pub name: &'static str,
    pub native: &'static str,
    /// Dialects or scripts to choose from: what the model calls each, and its name. Empty when there is one.
    pub variants: &'static [(&'static str, &'static str)],
}

const fn language(
    code: &'static str,
    name: &'static str,
    native: &'static str,
    variants: &'static [(&'static str, &'static str)],
) -> Language {
    Language { code, name, native, variants }
}

pub fn pack(id: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.id == id)
}

pub fn pack_with(language: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.languages.iter().any(|l| l.code == language))
}

/// Whether the language is written without spaces between words.
pub fn is_spaceless(language: &str) -> bool {
    ["zh", "yue", "ja", "th", "lo", "km", "my"].contains(&language.split('-').next().unwrap_or(language))
}

pub const PACKS: &[Pack] = &[
    Pack {
        id: "en-ru-uk",
        bytes: 33400935,
        sha1: "b3c9fc7d8f0270eaeae847dfb85d43e81450308f",
        languages: &[
            language("en", "English", "English", &[]),
            language("ru", "Russian", "Русский", &[]),
            language("uk", "Ukrainian", "Українська", &[]),
        ],
    },
    Pack {
        id: "en-es-it-pt",
        bytes: 32201841,
        sha1: "fa7fd4dd5521159511303a93b307cef17dfbd7b7",
        languages: &[
            language("es", "Spanish", "Español", &[]),
            language("it", "Italian", "Italiano", &[]),
            language("pt", "Portuguese", "Português", &[]),
        ],
    },
    Pack {
        id: "fr-de",
        bytes: 32274593,
        sha1: "12ade73014b8d33d2b7b12fa23b8e8fd5e9180e0",
        languages: &[
            language("fr", "French", "Français", &[]),
            language("de", "German", "Deutsch", &[]),
        ],
    },
    Pack {
        id: "ar",
        bytes: 31288207,
        sha1: "e5b5af55e1ffcb6a8810ac80c3f84070c519e02d",
        languages: &[
            language("ar", "Arabic", "العربية", &[("ar", "Standard"), ("ar-EG", "Egyptian"), ("ar-Levantine", "Levantine"), ("ar-Gulf", "Gulf"), ("ar-IQ", "Iraqi"), ("ar-MA", "Moroccan"), ("ar-DZ", "Algerian"), ("ar-TN", "Tunisian"), ("ar-LY", "Libyan"), ("ar-SD", "Sudanese"), ("ar-YE", "Yemeni"), ("ar-MR", "Mauritanian")]),
        ],
    },
    Pack {
        id: "zh",
        bytes: 37248441,
        sha1: "ba43ae0609a817720c61a403bf7f7dd3039740b4",
        languages: &[
            language("zh-Hans", "Chinese", "中文", &[("zh-Hans", "Simplified"), ("zh-Hant", "Traditional")]),
        ],
    },
    Pack {
        id: "yue",
        bytes: 39728127,
        sha1: "072482a3ba57013df0d1028769ff7af8dfa1e42d",
        languages: &[
            language("yue", "Cantonese", "粵語", &[]),
        ],
    },
    Pack {
        id: "ja",
        bytes: 38764152,
        sha1: "72c82e4d2acc91d8a00adabec8f50d2e7c1266e4",
        languages: &[
            language("ja", "Japanese", "日本語", &[("ja", "Kanji and kana"), ("ja-Hira", "Hiragana only"), ("ja-Kana", "Katakana only")]),
        ],
    },
    Pack {
        id: "ko",
        bytes: 37771646,
        sha1: "f9bdfb76ffc02fc10a2ae16b1b759f62f5679b08",
        languages: &[
            language("ko", "Korean", "한국어", &[]),
        ],
    },
    Pack {
        id: "hi-mr-ur",
        bytes: 31845599,
        sha1: "27176a4e7ca0cb5f1b4fe709a5c60c257c372aeb",
        languages: &[
            language("hi", "Hindi", "हिन्दी", &[("hi", "With English words"), ("hi-Deva", "Devanagari only")]),
            language("mr", "Marathi", "मराठी", &[("mr", "With English words"), ("mr-Deva", "Devanagari only")]),
            language("ur", "Urdu", "اردو", &[]),
        ],
    },
    Pack {
        id: "bn",
        bytes: 35834382,
        sha1: "ee34ebaeaf5d2688142e9a1fb9daab21744f19a0",
        languages: &[
            language("bn", "Bengali", "বাংলা", &[]),
        ],
    },
    Pack {
        id: "gu-bn-pa-si-or-as",
        bytes: 38290793,
        sha1: "55dd275c1bdfaf5ed1d01f5681bac8d145a0c1f2",
        languages: &[
            language("gu", "Gujarati", "ગુજરાતી", &[]),
            language("pa", "Punjabi", "ਪੰਜਾਬੀ", &[]),
            language("si", "Sinhala", "සිංහල", &[]),
            language("or", "Odia", "ଓଡ଼ିଆ", &[]),
            language("as", "Assamese", "অসমীয়া", &[]),
        ],
    },
    Pack {
        id: "ta-te-kn-ml",
        bytes: 38749394,
        sha1: "023013fca051f4992c716fc187a42eb3ffd15deb",
        languages: &[
            language("ta", "Tamil", "தமிழ்", &[]),
            language("te", "Telugu", "తెలుగు", &[]),
            language("kn", "Kannada", "ಕನ್ನಡ", &[]),
            language("ml", "Malayalam", "മലയാളം", &[]),
        ],
    },
    Pack {
        id: "fa",
        bytes: 35815700,
        sha1: "548616f1c77cf1bc24e23b851b1d4f83310f2871",
        languages: &[
            language("fa", "Persian", "فارسی", &[]),
        ],
    },
    Pack {
        id: "tr-az",
        bytes: 31313514,
        sha1: "1aaa2c366bd33dc6d269f126d5704a2b4aecc2c7",
        languages: &[
            language("tr", "Turkish", "Türkçe", &[]),
            language("az", "Azerbaijani", "Azərbaycanca", &[]),
        ],
    },
    Pack {
        id: "id-ms",
        bytes: 31307751,
        sha1: "e62b09365ba24bfeb475a8704dd6c37104669bf6",
        languages: &[
            language("id", "Indonesian", "Bahasa Indonesia", &[]),
            language("ms", "Malay", "Bahasa Melayu", &[]),
        ],
    },
    Pack {
        id: "vi",
        bytes: 36794081,
        sha1: "eeb9ddeb0ea627bf6e808eb1381d3c5a2d6fd790",
        languages: &[
            language("vi", "Vietnamese", "Tiếng Việt", &[]),
        ],
    },
    Pack {
        id: "th-lo",
        bytes: 36804890,
        sha1: "63c26a1290c918b402e7cb198f3a9e934bc73ff5",
        languages: &[
            language("th", "Thai", "ไทย", &[]),
            language("lo", "Lao", "ລາວ", &[]),
        ],
    },
    Pack {
        id: "my",
        bytes: 35838550,
        sha1: "43675ed1906ef782fd3e6638925d9512b7a50d9a",
        languages: &[
            language("my", "Burmese", "မြန်မာ", &[]),
        ],
    },
    Pack {
        id: "en-km",
        bytes: 30127841,
        sha1: "d27d2c9df9ecf6fdb60a7a4f5a08e22a402c2264",
        languages: &[
            language("km", "Khmer", "ខ្មែរ", &[]),
        ],
    },
    Pack {
        id: "nl-sv-no-da-is-af",
        bytes: 38278216,
        sha1: "3899856af968762647f00c6d296a93497e87b93b",
        languages: &[
            language("nl", "Dutch", "Nederlands", &[]),
            language("sv", "Swedish", "Svenska", &[]),
            language("no-Bokmål", "Norwegian", "Norsk", &[("no-Bokmål", "Bokmål"), ("no-Nynorsk", "Nynorsk")]),
            language("da", "Danish", "Dansk", &[]),
            language("is", "Icelandic", "Íslenska", &[]),
            language("af", "Afrikaans", "Afrikaans", &[]),
        ],
    },
    Pack {
        id: "pl-cs-sk",
        bytes: 31813790,
        sha1: "793fdfaa21522e330f0e2d62b8bd8154be4d40df",
        languages: &[
            language("pl", "Polish", "Polski", &[]),
            language("cs", "Czech", "Čeština", &[]),
            language("sk", "Slovak", "Slovenčina", &[]),
        ],
    },
    Pack {
        id: "bg-sr-hr-bs-sl-mk",
        bytes: 36792926,
        sha1: "b9ac452fb4267758da0232cb4420d6fa2fa7e804",
        languages: &[
            language("bg", "Bulgarian", "Български", &[]),
            language("sr", "Serbian", "Српски", &[("sr", "Cyrillic"), ("sr_latn", "Latin")]),
            language("hr", "Croatian", "Hrvatski", &[]),
            language("bs", "Bosnian", "Bosanski", &[]),
            language("sl", "Slovenian", "Slovenščina", &[]),
            language("mk", "Macedonian", "Македонски", &[]),
        ],
    },
    Pack {
        id: "hu-fi-et",
        bytes: 37774766,
        sha1: "06470ed242f8447ce4fbd9ff5474ab6a1bc18161",
        languages: &[
            language("hu", "Hungarian", "Magyar", &[]),
            language("fi", "Finnish", "Suomi", &[]),
            language("et", "Estonian", "Eesti", &[]),
        ],
    },
    Pack {
        id: "ro-sq",
        bytes: 36809390,
        sha1: "46092b338d97dc2892daa5025f33ea5ce5cccf6c",
        languages: &[
            language("ro", "Romanian", "Română", &[]),
            language("sq", "Albanian", "Shqip", &[]),
        ],
    },
    Pack {
        id: "el",
        bytes: 35845004,
        sha1: "5818dac493899ecc51719473660717419e3ff072",
        languages: &[
            language("el", "Greek", "Ελληνικά", &[]),
        ],
    },
    Pack {
        id: "he",
        bytes: 37799563,
        sha1: "31950e1a4d12af7f8964f91aefaf7d0b8449eb45",
        languages: &[
            language("he", "Hebrew", "עברית", &[]),
        ],
    },
    Pack {
        id: "lt-lv",
        bytes: 36807639,
        sha1: "86b59bf69fd4cba0d93dbf651f8c6f20320f57d8",
        languages: &[
            language("lt", "Lithuanian", "Lietuvių", &[]),
            language("lv", "Latvian", "Latviešu", &[]),
        ],
    },
    Pack {
        id: "be",
        bytes: 36771925,
        sha1: "4511fad2161cfce94c09f848f9a7ce9930f0c2af",
        languages: &[
            language("be", "Belarusian", "Беларуская", &[]),
        ],
    },
    Pack {
        id: "ka-hy",
        bytes: 36813389,
        sha1: "912d07579523bce90740b97f6c34507873ecd3dd",
        languages: &[
            language("ka", "Georgian", "ქართული", &[]),
            language("hy", "Armenian", "Հայերեն", &[]),
        ],
    },
    Pack {
        id: "kk-ky",
        bytes: 37766871,
        sha1: "2c7ee4f5d434a94861f4b47bc2fa406a59605ee1",
        languages: &[
            language("kk", "Kazakh", "Қазақша", &[]),
            language("ky", "Kyrgyz", "Кыргызча", &[]),
        ],
    },
    Pack {
        id: "uz",
        bytes: 34192850,
        sha1: "c401f86636f691edb358866ac1deafed68cc812f",
        languages: &[
            language("uz-Latn", "Uzbek", "Oʻzbekcha", &[("uz-Latn", "Latin"), ("uz-Latin-Russian", "Latin, with Russian words"), ("uz-Cyrl", "Cyrillic")]),
        ],
    },
    Pack {
        id: "tg",
        bytes: 36742404,
        sha1: "4890e8659d226ac50c34392eb592f522c1387aa7",
        languages: &[
            language("tg", "Tajik", "Тоҷикӣ", &[]),
        ],
    },
    Pack {
        id: "tk",
        bytes: 36778359,
        sha1: "4747052681da3087fc354083ac8924fad98e2e24",
        languages: &[
            language("tk", "Turkmen", "Türkmençe", &[]),
        ],
    },
    Pack {
        id: "tt-ba",
        bytes: 37754690,
        sha1: "a1416247f9cfb009222f5ae4fe6ee2463b132fdb",
        languages: &[
            language("tt", "Tatar", "Татарча", &[]),
            language("ba", "Bashkir", "Башҡортса", &[]),
        ],
    },
    Pack {
        id: "ku",
        bytes: 36787172,
        sha1: "de6b8d4792a4e1aaaba0ccf8cc228ff0fa72f65a",
        languages: &[
            language("ku-Kurmanji", "Kurdish", "Kurdî", &[("ku-Kurmanji", "Kurmanji"), ("ku-Sorani", "Sorani")]),
        ],
    },
    Pack {
        id: "mn",
        bytes: 36715471,
        sha1: "a41a44c3da359041fa0ba9e0a9220cd4bd11a799",
        languages: &[
            language("mn", "Mongolian", "Монгол", &[]),
        ],
    },
    Pack {
        id: "am",
        bytes: 36730123,
        sha1: "16a7dd25be899759c681947841406842d7687f32",
        languages: &[
            language("am", "Amharic", "አማርኛ", &[]),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_listed_once() {
        let languages = || PACKS.iter().flat_map(|p| p.languages);
        for unique in [|l: &Language| l.code, |l: &Language| l.name] {
            let mut all: Vec<_> = languages().map(unique).collect();
            all.sort();
            all.dedup();
            assert_eq!(all.len(), languages().count());
        }
        // The language's own code is its first variant.
        assert!(languages().all(|l| l.variants.first().is_none_or(|v| v.0 == l.code)));
    }
}
