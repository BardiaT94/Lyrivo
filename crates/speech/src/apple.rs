//! Apple's Speech framework. It works on the device where it can, else the sound goes to Apple.

use std::ptr::NonNull;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use block2::RcBlock;
use objc2::AllocAnyThread as _;
use objc2::rc::autoreleasepool;
use objc2_avf_audio::{AVAudioFormat, AVAudioPCMBuffer};
use objc2_foundation::{NSBundle, NSError, NSLocale, NSOperationQueue, NSString, ns_string};
use objc2_speech::{SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTaskHint, SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus as Status};

use crate::Said;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The language somebody is understood in, as "en-US". `None` where there is no service, or where the
/// program may not ask: macOS ends one whose bundle does not say what it wants speech for.
pub fn language() -> Option<String> {
    autoreleasepool(|_| {
        NSBundle::mainBundle().objectForInfoDictionaryKey(ns_string!("NSSpeechRecognitionUsageDescription"))?;
        let wanted: Vec<String> = NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect();
        // Safety: it takes nothing and has no rules about threads.
        let mut known: Vec<String> = unsafe { SFSpeechRecognizer::supportedLocales() }.iter().map(|l| l.localeIdentifier().to_string()).collect();
        known.sort();
        crate::best(&wanted, &known)
    })
}

/// Whether it may listen to words. Asks somebody the first time, and waits for the answer.
pub fn allowed() -> bool {
    // Safety: both may be called from any thread; the block only sends.
    match unsafe { SFSpeechRecognizer::authorizationStatus() } {
        Status::NotDetermined => {
            let (said, answer) = mpsc::channel();
            let block = RcBlock::new(move |s: Status| {
                let _ = said.send(s == Status::Authorized);
            });
            unsafe { SFSpeechRecognizer::requestAuthorization(&block) };
            answer.recv().unwrap_or(false)
        }
        s => s == Status::Authorized,
    }
}

/// Somebody is listened to; no more when this is dropped.
pub struct Listener {
    said: Arc<Mutex<Said>>,
    /// Sound, and `None` at its end.
    to: Sender<Option<Vec<i16>>>,
}

impl Listener {
    /// `language` is one of [`language`], `rate` how many samples a second come.
    pub fn open(language: &str, rate: u32) -> anyhow::Result<Listener> {
        let said = Arc::new(Mutex::new(Said::default()));
        let (to, from) = mpsc::channel::<Option<Vec<i16>>>();
        let (ready, began) = mpsc::channel();
        let (s, language) = (said.clone(), language.to_owned());
        // Apple's objects stay on the thread that made them.
        std::thread::Builder::new().name("speech".into()).spawn(move || {
            autoreleasepool(|_| {
                // Safety: the objects are used as Apple describes it, and only here. The block is called
                // on a queue of its own and only touches what has a lock.
                unsafe {
                    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(&language));
                    let service = SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale).filter(|r| r.isAvailable());
                    let format = AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), rate as f64, 1);
                    let (Some(service), Some(format)) = (service, format) else {
                        let _ = ready.send(false);
                        return;
                    };
                    // Not the main thread's, which draws.
                    service.setQueue(&NSOperationQueue::new());
                    let request = SFSpeechAudioBufferRecognitionRequest::new();
                    request.setShouldReportPartialResults(true);
                    request.setTaskHint(SFSpeechRecognitionTaskHint::Search);
                    let block = RcBlock::new(move |r: *mut SFSpeechRecognitionResult, e: *mut NSError| {
                        let mut said = lock(&s);
                        if let Some(r) = r.as_ref() {
                            let words = r.bestTranscription().formattedString().to_string();
                            // At the end an empty one may come, after all the words.
                            if !words.is_empty() {
                                said.words = words;
                            }
                            said.done |= r.isFinal();
                        }
                        if let Some(e) = e.as_ref() {
                            said.done = true;
                            said.error = Some(format!("{} {}: {}", e.domain(), e.code(), e.localizedDescription()));
                        }
                    });
                    let task = service.recognitionTaskWithRequest_resultHandler(&request, &block);
                    let _ = ready.send(true);
                    while let Ok(sound) = from.recv() {
                        match sound {
                            Some(sound) => autoreleasepool(|_| {
                                if let Some(b) = buffer(&format, &sound) {
                                    request.appendAudioPCMBuffer(&b);
                                }
                            }),
                            None => request.endAudio(),
                        }
                    }
                    task.cancel();
                }
            });
        })?;
        anyhow::ensure!(began.recv().unwrap_or(false), "the speech service is not available");
        Ok(Listener { said, to })
    }

    pub fn feed(&self, sound: Vec<i16>) {
        if !sound.is_empty() {
            let _ = self.to.send(Some(sound));
        }
    }

    /// No more sound comes; the last words may.
    pub fn end(&self) {
        let _ = self.to.send(None);
    }

    pub fn said(&self) -> Said {
        lock(&self.said).clone()
    }
}

/// Safety: `format` is one channel of floats.
unsafe fn buffer(format: &AVAudioFormat, sound: &[i16]) -> Option<objc2::rc::Retained<AVAudioPCMBuffer>> {
    unsafe {
        let count = sound.len() as u32;
        let b = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), format, count)?;
        b.setFrameLength(count);
        let channels = NonNull::new(b.floatChannelData())?;
        let to = std::slice::from_raw_parts_mut(channels.as_ref().as_ptr(), sound.len());
        for (t, s) in to.iter_mut().zip(sound) {
            *t = *s as f32 / 32768.0;
        }
        Some(b)
    }
}
