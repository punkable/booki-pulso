use super::*;
use booki_estudio::timeline::ripple;

impl Editor {
    pub fn speech(&mut self, hwnd: HWND) {
        use booki_estudio::speech;
        let Some(clip) = self
            .clips
            .get(self.selected)
            .filter(|c| c.audio && c.gain > 0)
            .cloned()
        else {
            self.status = "Selecciona un fragmento con audio y volumen mayor que cero.";
            return;
        };
        let duration = clip.end - clip.start;
        if duration > speech::MAX_MS {
            self.status = "Selecciona hasta 10 minutos. Usa Dividir para elegir el fragmento.";
            return;
        }
        if std::env::var("BOOKI_SPEECH_PIPE").as_deref() != Ok("1") {
            self.status = "Abre el editor desde una versión compatible de Booki.";
            return;
        }
        self.player.pause(hwnd);
        let ask = format!(
            "Se enviará a OpenCode Go (MiMo v2.6 Flash) solo el audio seleccionado.\n\n{}\nPista {} · Del segundo {:.3} al {:.3} del archivo\nDuración {:.3} s · Hasta {} solicitudes con cargo a tu cuota.\n\nSe excluyen imágenes, nombres de archivo y otras pistas. Podrás revisar el texto antes de aplicarlo. ¿Enviar el audio?",
            clip.name(),
            clip.track.unwrap_or(0) + 1,
            clip.start as f64 / 1000.,
            clip.end as f64 / 1000.,
            duration as f64 / 1000.,
            duration.div_ceil(30000)
        );
        if unsafe {
            MessageBoxW(
                hwnd,
                wide(&ask).as_ptr(),
                wide("Transcribir con OpenCode Go").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2,
            )
        } != IDYES
        {
            return;
        }
        let exe = self.exe.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.speech_cancel = Some(cancel.clone());
        self.status = "Transcribiendo con OpenCode Go… Esc para detener los envíos restantes.";
        self.job(hwnd, move || {
            let result = clip
                .speech_pcm(&exe)
                .map_err(|_| "No se pudo aislar el audio elegido.")
                .and_then(|pcm| {
                    speech::request(
                        &pcm,
                        clip.at,
                        &cancel,
                        io::stdout().lock(),
                        io::stdin().lock(),
                    )
                });
            Ok(Done::Speech(result, clip.at, clip.finish()))
        });
    }
    pub fn review_speech(
        &mut self,
        hwnd: HWND,
        lines: Vec<booki_estudio::notes::Caption>,
        a: u64,
        b: u64,
    ) {
        let mut message = format!("OpenCode Go propuso {} subtítulos.\n\n", lines.len());
        for s in lines.iter().take(5) {
            message.push_str(&format!(
                "{:.2} s    {}\n",
                s.at as f64 / 1000.,
                s.text.chars().take(90).collect::<String>()
            ));
        }
        if lines.len() > 5 {
            message.push_str("…\n");
        }
        message.push_str("\n¿Sustituir los subtítulos de este intervalo? Se conservan los demás. Puedes deshacer con Ctrl + Z.");
        match booki_estudio::speech::merge(&self.notes, lines, a, b) {
            Ok(captions) => {
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        wide(&message).as_ptr(),
                        wide("Revisar transcripción").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2,
                    )
                } == IDYES
                {
                    self.checkpoint();
                    self.notes.captions = captions;
                    self.text_panel = true;
                    self.caption_scroll = self
                        .notes
                        .captions
                        .iter()
                        .position(|s| s.at >= a)
                        .unwrap_or(0);
                    self.seek(hwnd, a, false);
                    self.status = "Subtítulos aplicados. Revisa las frases y sus tiempos.";
                } else {
                    self.status = "Propuesta descartada. Se conserva el texto anterior.";
                }
            }
            Err(s) => self.status = s,
        }
    }

    pub fn changed(&mut self, hwnd: HWND) {
        self.fit();
        self.seek(hwnd, self.player.pos, false);
        self.schedule(hwnd);
    }
    pub fn captions(&mut self, hwnd: HWND) {
        let selected = self
            .notes
            .captions
            .iter()
            .position(|s| (s.at..s.end).contains(&self.player.pos));
        let choice = unsafe {
            let menu = CreatePopupMenu();
            let put = |id, s: &str| {
                AppendMenuW(menu, MF_STRING, id, wide(&s.replace('&', "&&")).as_ptr());
            };
            put(5, "Añadir o editar en el cursor    Ctrl + T");
            put(1, "Importar subtítulos SRT…");
            if !self.notes.captions.is_empty() {
                put(2, "Guardar subtítulos SRT…");
                put(
                    6,
                    if self.notes.burn {
                        "Desactivar subtítulos en el MP4"
                    } else {
                        "Incrustar subtítulos en el MP4"
                    },
                );
            }
            if self.clips.get(self.selected).is_some_and(|c| c.audio) {
                put(8, "Transcribir con OpenCode Go…");
                if booki_estudio::notes::local_model().is_some() {
                    put(7, "Transcribir en el equipo con Whisper…");
                }
            }
            if selected.is_some() {
                put(3, "Eliminar solo el subtítulo actual");
                put(4, "Cortar esta frase del montaje…");
            }
            for (i, caption) in self
                .notes
                .captions
                .iter()
                .enumerate()
                .skip(
                    selected
                        .unwrap_or_else(|| {
                            self.notes
                                .captions
                                .partition_point(|s| s.at < self.player.pos)
                        })
                        .saturating_sub(5),
                )
                .take(14)
            {
                put(
                    i + 100,
                    &format!(
                        "{:02}:{:02}    {}",
                        caption.at / 60000,
                        caption.at / 1000 % 60,
                        caption.text.chars().take(66).collect::<String>()
                    ),
                );
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let result = TrackPopupMenu(menu, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null());
            DestroyMenu(menu);
            result
        };
        match choice {
            6 => {
                self.checkpoint();
                self.notes.burn = !self.notes.burn;
                self.status = if self.notes.burn {
                    "Se incluirán los subtítulos en el MP4."
                } else {
                    "Subtítulos solo en el proyecto."
                };
            }
            8 => self.speech(hwnd),
            7 => {
                let Some((cli, model)) = booki_estudio::notes::local_model() else {
                    self.status = "Configura BOOKI_WHISPER_CLI y BOOKI_WHISPER_MODEL para transcribir localmente.";
                    return;
                };
                if unsafe {
                    MessageBoxW(hwnd,wide("Se transcribirá el audio del clip seleccionado con Whisper local. Al terminar se sustituirán los subtítulos. Puedes deshacerlo. ¿Continuar?").as_ptr(),wide("Transcripción local").as_ptr(),MB_YESNO|MB_DEFBUTTON2)
                } == IDYES
                {
                    let clip = self.clips[self.selected].clone();
                    let exe = self.exe.clone();
                    self.status = "Transcribiendo en este equipo…";
                    self.job(hwnd, move || {
                        clip.transcribe(&exe, &cli, &model).map(Done::Transcript)
                    });
                }
            }
            5 => self.edit_text(hwnd),
            1 => {
                if let Some(path) = choose_kind(hwnd, false, false, None, true) {
                    match Notes::read(&path) {
                        Ok(captions) => {
                            self.checkpoint();
                            self.notes.captions = captions;
                            self.status = "Subtítulos importados. Puedes exportarlos como SRT.";
                        }
                        Err(_) => {
                            self.status = "No se pudo leer el SRT. Comprueba que esté en UTF-8."
                        }
                    }
                }
            }
            2 => {
                if let Some(path) = choose_kind(hwnd, true, false, None, true) {
                    self.status = if self.notes.write(&path).is_ok() {
                        "Subtítulos guardados."
                    } else {
                        "Usa un nombre nuevo con extensión .srt."
                    }
                }
            }
            3 | 4 => {
                if let Some(index) = selected {
                    let s = &self.notes.captions[index];
                    let (a, b) = (s.at, s.end);
                    if choice == 3 {
                        self.checkpoint();
                        self.notes.captions.remove(index);
                    } else if unsafe {
                        MessageBoxW(hwnd,wide(&format!("Se cortará la imagen y el sonido de todas las capas entre {:.3} y {:.3} s. ¿Eliminar «{}»?",a as f64/1000.,b as f64/1000.,s.text)).as_ptr(),wide("Cortar frase").as_ptr(),MB_YESNO|MB_DEFBUTTON2)
                    } == IDYES
                    {
                        self.cut_range(hwnd, a, b);
                    }
                }
            }
            i if i >= 100 => {
                if let Some(s) = self.notes.captions.get(i as usize - 100) {
                    self.seek(hwnd, s.at, false)
                }
            }
            _ => {}
        }
    }
    fn cut_range(&mut self, hwnd: HWND, a: u64, b: u64) {
        let Some(next) = ripple(&self.clips, a, b) else {
            self.status = "El corte supera el límite de capas.";
            return;
        };
        self.checkpoint();
        self.clips = next;
        self.notes.cut(a, b);
        self.player.pos = a;
        self.changed(hwnd);
    }
    pub fn tools(&mut self, hwnd: HWND, id: usize) {
        let i = self.selected;
        let pos = self.notes.time(self.notes.frame(self.player.pos));
        match id {
            54 => {
                self.graph_open = !self.graph_open;
                self.status = "Arrastra los puntos de la curva para controlar el movimiento.";
                return;
            }
            52 => {
                self.checkpoint();
                self.notes.sixty = !self.notes.sixty;
                self.film = Default::default();
                self.player.pos = self.notes.time(self.notes.frame(pos));
                self.changed(hwnd);
                return;
            }
            53 if self.clips.get(i).is_some_and(|c| c.video) => {
                self.checkpoint();
                let c = &mut self.clips[i];
                c.curve = c.curve.next();
                self.changed(hwnd);
                return;
            }
            30 => {
                self.layout.swapped = !self.layout.swapped;
                self.save_layout();
                return;
            }
            31 => {
                self.layout = Default::default();
                self.save_layout();
                return;
            }
            36 => {
                if self.clips.is_empty() {
                    return;
                }
                self.checkpoint();
                match self.notes.marks.binary_search(&pos) {
                    Ok(k) => {
                        self.notes.marks.remove(k);
                    }
                    Err(k) if self.notes.marks.len() < 512 => self.notes.marks.insert(k, pos),
                    _ => self.status = "Máximo de 512 marcas.",
                }
                return;
            }
            37 => {
                self.captions(hwnd);
                return;
            }
            38 => {
                self.zoom = self.max_zoom();
                self.schedule(hwnd);
                return;
            }
            39 => {
                self.animation = !self.animation;
                return;
            }
            50 | 51 => {
                let target = if id == 50 {
                    self.notes.marks.iter().rev().find(|&&m| m < pos)
                } else {
                    self.notes.marks.iter().find(|&&m| m > pos)
                };
                if let Some(&ms) = target {
                    self.seek(hwnd, ms, false)
                }
                return;
            }
            _ => {}
        }
        let Some(clip) = self.clips.get(i) else {
            return;
        };
        if matches!(id, 32 | 33 | 55) && self.clips.len() >= MAX {
            self.status = "No queda espacio para otro fragmento.";
            return;
        }
        match id {
            55 => {
                let mut copy = clip.clone();
                copy.at = self
                    .clips
                    .iter()
                    .filter(|c| c.track == copy.track)
                    .map(Clip::finish)
                    .max()
                    .unwrap_or(0);
                if copy.at > 86_400_000 {
                    self.status = "El montaje supera el límite de tiempo.";
                    return;
                }
                self.checkpoint();
                self.selected = self.clips.len();
                self.player.pos = copy.at;
                self.clips.push(copy);
                self.media_scroll = self.selected.saturating_sub(1);
            }
            56 | 57 => {
                let Some((left, right)) = clip.split(pos) else {
                    self.status = "Sitúa el cursor dentro del clip para recortar.";
                    return;
                };
                self.checkpoint();
                self.clips[i] = if id == 56 { right } else { left };
            }
            58 | 59 => {
                let times = clip
                    .keys
                    .iter()
                    .filter(|k| (clip.start..clip.end).contains(&k.ms))
                    .map(|k| clip.at + k.ms - clip.start);
                let target = if id == 58 {
                    times.rev().find(|&t| t < self.player.pos)
                } else {
                    times.into_iter().find(|&t| t > self.player.pos)
                };
                if let Some(at) = target {
                    self.seek(hwnd, at, false)
                } else {
                    self.status = "Sin más claves en esta dirección."
                }
                return;
            }
            32 => {
                let Some((a, b)) = clip.split(pos) else {
                    self.status = "Sitúa el cursor dentro del clip. Deja un fotograma a cada lado.";
                    return;
                };
                self.checkpoint();
                self.clips[i] = a;
                self.clips.insert(i + 1, b);
                self.selected += 1;
            }
            33 if clip.video && clip.audio => {
                self.checkpoint();
                if let Some(sound) = self.clips[i].detach() {
                    self.clips.insert(i + 1, sound);
                    self.selected += 1;
                }
            }
            33 => {
                self.status = "Selecciona un vídeo que todavía tenga el audio unido.";
                return;
            }
            34 => {
                self.checkpoint();
                self.clips.remove(i);
            }
            35 => {
                let (a, b) = (clip.at, clip.finish());
                if unsafe {
                    MessageBoxW(hwnd,wide("Se quitará este intervalo en todas las capas y se cerrará el hueco. ¿Continuar?").as_ptr(),wide("Eliminar y cerrar hueco").as_ptr(),MB_YESNO|MB_DEFBUTTON2)
                } == IDYES
                {
                    self.cut_range(hwnd, a, b);
                }
                return;
            }
            40..=48 if clip.video => {
                if !(clip.at..clip.finish()).contains(&pos) {
                    self.status = "Sitúa el cursor sobre el vídeo seleccionado.";
                    return;
                }
                let mut next = clip.clone();
                let mut key = clip.key(pos);
                match id {
                    41 | 42 => key.zoom = (key.zoom + if id == 41 { -5 } else { 5 }).clamp(10, 200),
                    43 | 44 => key.x = (key.x + if id == 43 { -2 } else { 2 }).clamp(-100, 100),
                    45 | 46 => key.y = (key.y + if id == 45 { -2 } else { 2 }).clamp(-100, 100),
                    47 | 48 => {
                        key.alpha = (key.alpha + if id == 47 { -5 } else { 5 }).clamp(0, 100)
                    }
                    _ => {}
                }
                if id == 40 && clip.keys.iter().any(|k| k.ms == key.ms) {
                    next.keys.retain(|k| k.ms != key.ms);
                } else if !next.put_key(key) {
                    self.status = "Máximo de 16 fotogramas clave por clip.";
                    return;
                }
                self.checkpoint();
                self.clips[i] = next;
            }
            _ => return,
        }
        self.changed(hwnd);
    }
}

impl Editor {
    pub fn edit_text(&mut self, hwnd: HWND) {
        if self.clips.is_empty()
            || self.job.is_some()
            || self.drag.is_some()
            || self.input.is_some()
        {
            return;
        }
        self.player.pause(hwnd);
        let at = self.player.pos;
        let index = self
            .notes
            .captions
            .iter()
            .position(|s| (s.at..s.end).contains(&at));
        let initial = index.map_or("", |i| self.notes.captions[i].text.as_str());
        unsafe {
            let field = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                wide("EDIT").as_ptr(),
                wide(initial).as_ptr(),
                WS_VISIBLE | WS_CHILD | ES_AUTOHSCROLL as u32,
                self.physical(260 + self.side()),
                self.physical(self.top() - 189),
                self.physical(self.width - 520 - 2 * self.side()),
                self.physical(32),
                hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !field.is_null() {
                self.input = Some((field, index));
                self.status = "Escribe el subtítulo. Intro guarda y Esc cancela.";
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(field);
            }
        }
    }
    pub fn finish_text(&mut self, hwnd: HWND, accept: bool) {
        let Some((field, index)) = self.input.take() else {
            return;
        };
        let mut buf = [0; 2049];
        let text = unsafe {
            let n = GetWindowTextW(field, buf.as_mut_ptr(), 2049);
            DestroyWindow(field);
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd);
            String::from_utf16_lossy(&buf[..n as usize])
        };
        let text = text.trim();
        self.status = "Edición cancelada.";
        if accept && !text.is_empty() {
            if text.len() > 2048 || self.notes.captions.len() >= 2000 && index.is_none() {
                self.status = "El subtítulo supera el límite.";
                return;
            }
            let at = self.player.pos;
            let end = self
                .notes
                .captions
                .iter()
                .find(|s| s.at > at)
                .map_or(length(&self.clips), |s| s.at)
                .min(at + 2000);
            if index.is_none() && at >= end {
                return;
            }
            self.checkpoint();
            if let Some(i) = index {
                self.notes.captions[i].text = text.into();
            } else {
                self.notes.captions.push(booki_estudio::notes::Caption {
                    at,
                    end,
                    text: text.into(),
                });
                self.notes.captions.sort_by_key(|s| s.at);
            }
            self.status = "Subtítulo actualizado. Guarda el SRT desde el menú de subtítulos.";
        }
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
    }
}
