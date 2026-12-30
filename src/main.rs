#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

const VIDEO: [u32; 6] = [2160, 1440, 1080, 720, 480, 360];
const AUDIO: [u32; 4] = [320, 256, 192, 128];

enum Msg {
    Progreso(f32),
    Estado(String),
    Fin(Result<(), String>),
}

struct App {
    url: String,
    mp3: bool,
    video: u32,
    audio: u32,
    carpeta: PathBuf,
    progreso: f32,
    estado: String,
    rx: Option<Receiver<Msg>>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            url: String::new(),
            mp3: false,
            video: 1080,
            audio: 192,
            carpeta: dirs::download_dir().unwrap_or_else(|| PathBuf::from(".")),
            progreso: 0.0,
            estado: "Pega un enlace para empezar".into(),
            rx: None,
        }
    }
}

fn argumentos(url: &str, mp3: bool, video: u32, audio: u32, carpeta: &PathBuf) -> Command {
    let mut c = Command::new("yt-dlp");
    c.args(["--newline", "--no-playlist", "--encoding", "utf-8", "-P"]).arg(carpeta);
    if mp3 {
        let kbps = format!("{audio}K");
        let nombre = format!("%(title).100B [{audio}kbps].%(ext)s");
        c.args(["-x", "--audio-format", "mp3", "--audio-quality", &kbps, "-o", &nombre]);
    } else {
        // Respeta la resolución elegida y prefiere H.264/AAC (mejor para editar)
        let orden = format!("res:{video},vcodec:h264,acodec:aac");
        c.args(["-f", "bv*+ba/b", "-S", &orden, "--merge-output-format", "mp4"]);
        c.args(["--remux-video", "mp4", "-o", "%(title).100B [%(height)sp].%(ext)s"]);
    }
    c.arg("--").arg(url);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c
}

fn descargar(mut cmd: Command, tx: Sender<Msg>, ctx: egui::Context) {
    let enviar = |m: Msg| {
        let _ = tx.send(m);
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    };
    let mut hijo = match cmd.spawn() {
        Ok(h) => h,
        Err(e) => return enviar(Msg::Fin(Err(format!("No pude ejecutar yt-dlp: {e}")))),
    };
    // stderr se lee aparte para que el proceso no se bloquee
    let mut err = hijo.stderr.take().unwrap();
    let errores = thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    for linea in BufReader::new(hijo.stdout.take().unwrap()).lines().map_while(Result::ok) {
        if let Some(resto) = linea.strip_prefix("[download]") {
            if let Some((n, _)) = resto.trim().split_once('%') {
                if let Ok(p) = n.parse::<f32>() {
                    enviar(Msg::Progreso(p / 100.0));
                }
            }
        }
        enviar(Msg::Estado(linea));
    }
    let ok = hijo.wait().map(|s| s.success()).unwrap_or(false);
    let texto = errores.join().unwrap_or_default();
    enviar(Msg::Fin(if ok {
        Ok(())
    } else {
        Err(texto.lines().rev().find(|l| l.starts_with("ERROR")).unwrap_or("La descarga falló").into())
    }));
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut terminado = false;
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Progreso(p) => self.progreso = p,
                    Msg::Estado(s) => self.estado = s,
                    Msg::Fin(r) => {
                        terminado = true;
                        self.estado = match r {
                            Ok(()) => {
                                self.progreso = 1.0;
                                "✔ Descarga completa".into()
                            }
                            Err(e) => e,
                        };
                    }
                }
            }
        }
        if terminado {
            self.rx = None;
        }
        let libre = self.rx.is_none();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("YtBajar");
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.url)
                .hint_text("https://www.youtube.com/watch?v=...")
                .desired_width(f32::INFINITY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mp3, false, "MP4 (video)");
                ui.radio_value(&mut self.mp3, true, "MP3 (audio)");
            });
            let (valor, lista, unidad): (&mut u32, &[u32], &str) = if self.mp3 {
                (&mut self.audio, &AUDIO, " kbps")
            } else {
                (&mut self.video, &VIDEO, "p")
            };
            egui::ComboBox::from_label("Calidad")
                .selected_text(format!("{valor}{unidad}"))
                .show_ui(ui, |ui| {
                    for &q in lista {
                        ui.selectable_value(valor, q, format!("{q}{unidad}"));
                    }
                });
            ui.horizontal(|ui| {
                if ui.button("📁 Carpeta").clicked() {
                    if let Some(c) = rfd::FileDialog::new().set_directory(&self.carpeta).pick_folder() {
                        self.carpeta = c;
                    }
                }
                ui.label(self.carpeta.display().to_string());
            });
            ui.add_space(8.0);
            let puede = libre && !self.url.trim().is_empty();
            if ui.add_enabled(puede, egui::Button::new("⬇ Descargar")).clicked() {
                let cmd = argumentos(self.url.trim(), self.mp3, self.video, self.audio, &self.carpeta);
                let (tx, rx) = channel();
                let ctx = ctx.clone();
                self.rx = Some(rx);
                self.progreso = 0.0;
                self.estado = "Obteniendo información…".into();
                thread::spawn(move || descargar(cmd, tx, ctx));
            }
            ui.add(egui::ProgressBar::new(self.progreso).show_percentage());
            ui.label(&self.estado);
        });
    }
}

fn main() -> eframe::Result {
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([500.0, 340.0]),
        ..Default::default()
    };
    eframe::run_native("YtBajar", opciones, Box::new(|_| Ok(Box::<App>::default())))
}
