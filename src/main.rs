use std::fs::File;
use std::num::{NonZeroU16, NonZeroU32};
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, TrackType, probe::Hint};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};

fn main() {
    let file_path = "assets/spectre.mp3";
    println!("\nloading audio: {}", file_path);

    match play_audio(file_path) {
        Ok(_) => println!("\nplayback finished"),
        Err(error) => eprintln!("\nerror: {}", error),
    }
}

fn play_audio(file_path: &str) -> Result<(), Box<dyn std::error::Error>> {

    // open audio file
    let file = File::open(file_path)?;

    // create a media source stream
    let media_stream = MediaSourceStream::new(
        Box::new(file),
        Default::default(),
    );

    // provide file extension as a format hint
    let mut hint = Hint::new();

    if let Some(extension) = Path::new(file_path)
        .extension()
        .and_then(|ext| ext.to_str())
    {
        hint.with_extension(extension);
    }

    // identify the audio format by probing the file
    let mut format = symphonia::default::get_probe().probe(
        &hint,
        media_stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    // find default audio track
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio track found")?;

    let track_id = track.id;

    // create the decoder
    let codec_params = track
        .codec_params
        .as_ref()
        .ok_or("missing codec params")?;

    let audio_params = codec_params
        .audio()
        .ok_or("track does not contain audio parameters")?;

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(
            audio_params,
            &AudioDecoderOptions::default()
        )?;

    // storage for decoded PCM samples
    let mut samples: Vec<f32> = Vec::new();
    let mut sample_rate: Option<u32> = None;
    let mut channels: Option<u16> = None;

    println!("\ndecoding audio...");

    // decode packets
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(audio_buffer) => {

                // read audio specifications
                let spec = audio_buffer.spec();

                sample_rate = Some(spec.rate());
                channels = Some(spec.channels().count() as u16);

                // convert decoded audio into interleaved f32 samples
                let mut packet_samples = vec![
                    0.0_f32;
                    audio_buffer.samples_interleaved()
                ];

                audio_buffer.copy_to_slice_interleaved(&mut packet_samples);
                samples.extend_from_slice(&packet_samples);
            }

            Err(Error::DecodeError(_)) => {
                continue;
            }

            Err(error) => {
                return Err(Box::new(error));
            }
        }
    }

    // validate decoded data
    if samples.is_empty() {
        return Err("no audio samples decoded".into());
    }

    let sample_rate = sample_rate
        .ok_or("could not determine sample rate")?;

    let channels = channels
        .ok_or("could not determine channel count")?;

    println!("\naudio successfully decoded");

    println!("\nsample rate: {} hz", sample_rate);
    println!("channels: {}", channels);
    println!("total samples: {}", samples.len());

    // initialize audio output
    println!("\ninitializing audio output");

    let mut output = DeviceSinkBuilder::open_default_sink()?;
    output.log_on_drop(false);

    let player = Player::connect_new(output.mixer());

    // convert sample to rodio audio source
    let source = SamplesBuffer::new(
        NonZeroU16::new(channels)
            .ok_or("invalid channel count")?,

        NonZeroU32::new(sample_rate)
            .ok_or("invalid sample rate")?,

        samples,
    );

    // play audio
    println!("\nplaying audio...\n");

    player.append(source);
    player.sleep_until_end();

    Ok(())
}