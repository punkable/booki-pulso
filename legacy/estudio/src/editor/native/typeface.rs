use super::*;
use windows::core::HSTRING;
fn letters(factory: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    const CUTS: [&[u8]; 3] = [
        include_bytes!("../../../../ui/fonts/text-400.ttf"),
        include_bytes!("../../../../ui/fonts/text-600.ttf"),
        include_bytes!("../../../../ui/fonts/display-600.ttf"),
    ];
    thread_local! {
        static READ: std::cell::OnceCell<Option<IDWriteFontCollection>> =
            const { std::cell::OnceCell::new() };
    }
    let read = || -> Result<IDWriteFontCollection> {
        // Windows 10 has it since the end of 2017.
        let factory5: IDWriteFactory5 = factory.cast()?;
        unsafe {
            let loader = factory5.CreateInMemoryFontFileLoader()?;
            factory5.RegisterFontFileLoader(&loader)?;
            let all = factory5.CreateFontSetBuilder()?;
            for cut in CUTS {
                let file = loader.CreateInMemoryFontFileReference(
                    factory,
                    cut.as_ptr().cast(),
                    cut.len() as u32,
                    None,
                )?;
                all.AddFontFile(&file)?;
            }
            factory5
                .CreateFontCollectionFromFontSet(&all.CreateFontSet()?)?
                .cast()
        }
    };
    READ.with(|kept| kept.get_or_init(|| read().ok()).clone())
}

type Label = (String, i32, i32, i32, bool);
pub(super) struct Fonts {
    factory: IDWriteFactory,
    own: Option<IDWriteFontCollection>,
    formats: RefCell<HashMap<(i32, bool), IDWriteTextFormat>>,
    labels: RefCell<HashMap<Label, IDWriteTextLayout>>,
}
impl Fonts {
    pub fn new() -> Result<Self> {
        let factory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let own = letters(&factory);
        Ok(Self {
            factory,
            own,
            formats: RefCell::default(),
            labels: RefCell::default(),
        })
    }
    fn format(&self, size: i32, center: bool) -> Result<IDWriteTextFormat> {
        let mut formats = self.formats.borrow_mut();
        if let Some(f) = formats.get(&(size, center)) {
            return Ok(f.clone());
        }
        let glyph = size > 100;
        let family = if glyph {
            "Segoe MDL2 Assets"
        } else if self.own.is_none() {
            "Segoe UI"
        } else if size <= -18 {
            "Booki Display"
        } else {
            "Booki Text"
        };
        unsafe {
            let f = self.factory.CreateTextFormat(
                &HSTRING::from(family),
                if glyph { None } else { self.own.as_ref() },
                if size < 0 {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                if glyph {
                    (size - 100) as f32
                } else {
                    size.abs() as f32
                },
                windows::core::w!("es"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if center {
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
            }
            let end = self.factory.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &end,
            )?;
            formats.insert((size, center), f.clone());
            Ok(f)
        }
    }
    pub fn layout(
        &self,
        s: &str,
        size: i32,
        w: i32,
        h: i32,
        center: bool,
    ) -> Result<IDWriteTextLayout> {
        let key = (s.to_owned(), size, w, h, center);
        let mut labels = self.labels.borrow_mut();
        if let Some(layout) = labels.get(&key) {
            return Ok(layout.clone());
        }
        let f = self.format(size, center)?;
        let text: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&text, &f, w as f32, h as f32)?;
            if s.contains(':') {
                let even = self.factory.CreateTypography()?;
                even.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                })?;
                layout.SetTypography(
                    &even,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: text.len() as u32,
                    },
                )?;
            }
            if labels.len() >= 384 {
                labels.clear()
            }
            labels.insert(key, layout.clone());
            Ok(layout)
        }
    }
}

impl Fonts {
    pub fn subtitle(
        &self,
        s: &str,
        face: booki_estudio::cinema::Type,
        em: i32,
        w: i32,
        h: i32,
    ) -> Result<IDWriteTextLayout> {
        use booki_estudio::cinema::Type;
        // A disjoint key range keeps caption typography out of the interface styles.
        let key = (s.to_owned(), 1000 + (face as i32) * 512 + em, w, h, true);
        let mut labels = self.labels.borrow_mut();
        if let Some(l) = labels.get(&key) {
            return Ok(l.clone());
        }
        let serif = face == Type::Editorial;
        unsafe {
            let f = self.factory.CreateTextFormat(
                &HSTRING::from(face.family()),
                None,
                if serif {
                    DWRITE_FONT_WEIGHT_NORMAL
                } else {
                    DWRITE_FONT_WEIGHT_BOLD
                },
                if serif {
                    DWRITE_FONT_STYLE_ITALIC
                } else {
                    DWRITE_FONT_STYLE_NORMAL
                },
                DWRITE_FONT_STRETCH_NORMAL,
                em as f32,
                windows::core::w!("es"),
            )?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_FAR)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            let content = s.encode_utf16().collect::<Vec<_>>();
            let layout = self
                .factory
                .CreateTextLayout(&content, &f, w as f32, h as f32)?;
            if labels.len() >= 384 {
                labels.clear();
            }
            labels.insert(key, layout.clone());
            Ok(layout)
        }
    }
}
