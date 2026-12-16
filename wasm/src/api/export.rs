use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};

use wasm_bindgen::prelude::wasm_bindgen;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use super::MointoCore;
use crate::app::clip::AssetId;
use crate::app::composition::Asset;
use crate::app::project::Project;
use crate::core::image::Image;

#[derive(serde::Serialize)]
struct OrderedCompositionManifest<'a> {
    settings: &'a serde_json::Value,
    clips: &'a serde_json::Value,
    layers: &'a serde_json::Value,
}

#[wasm_bindgen]
impl MointoCore {
    pub fn export_aup2(&self) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| js_error("No project is open"))?;
        let composition = project.composition();
        let settings = &composition.settings;
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        archive
            .add_directory("assets/", options)
            .map_err(js_error)?;
        let mut written_assets = HashSet::new();
        let mut manifest = format!(
            "[project]\r\nfile=project.aup2\r\ndisplay.scene=0\r\n\r\n[scene.0]\r\nscene=0\r\nname=Root\r\nvideo.width={}\r\nvideo.height={}\r\nvideo.rate={}\r\nvideo.scale=1\r\naudio.rate=48000\r\ncursor.frame={}\r\ndisplay.frame={}\r\ndisplay.layer=0\r\ndisplay.zoom=10000\r\ndisplay.order=0\r\ndisplay.camera=\r\n",
            settings.width, settings.height, settings.frame_rate, settings.start_frame, settings.start_frame
        );
        let mut object_index = 0;
        for clip in &composition.clips {
            if matches!(&clip.content, crate::app::clip::ClipContent::Group { .. }) {
                continue;
            }
            let layer = composition
                .layers
                .iter()
                .position(|item| item.id == clip.metadata.layer_id)
                .unwrap_or(0);
            let end = clip
                .metadata
                .start
                .saturating_add(clip.metadata.duration.saturating_sub(1));
            let object_name = aup2_object_name(&clip.metadata.name);
            match &clip.content {
                crate::app::clip::ClipContent::Group { .. } => unreachable!(),
                crate::app::clip::ClipContent::Image { asset_id, .. } => {
                    let asset = composition.assets.get(asset_id).ok_or_else(|| {
                        js_error(format!("Clip references missing asset {asset_id}"))
                    })?;
                    let Asset::Image(image) = asset else {
                        return Err(js_error("Image clip references non-image asset"));
                    };
                    if written_assets.insert(*asset_id) {
                        archive
                            .start_file(format!("assets/{asset_id}.png"), options)
                            .map_err(js_error)?;
                        let mut encoder =
                            png::Encoder::new(&mut archive, image.width, image.height);
                        encoder.set_color(png::ColorType::Rgba);
                        encoder.set_depth(png::BitDepth::Eight);
                        let mut writer = encoder.write_header().map_err(js_error)?;
                        writer.write_image_data(&image.data).map_err(js_error)?;
                    }
                    let mut segment_starts = vec![clip.metadata.start];
                    segment_starts.extend(
                        clip.keyframes
                            .iter()
                            .filter(|key| {
                                !key.preview
                                    && key.frame > clip.metadata.start
                                    && key.frame <= end
                                    && matches!(
                                        key.property.as_str(),
                                        "position" | "rotation" | "scale" | "anchor" | "opacity"
                                    )
                            })
                            .map(|key| key.frame),
                    );
                    segment_starts.sort_unstable();
                    segment_starts.dedup();

                    for (segment_index, segment_start) in segment_starts.iter().copied().enumerate()
                    {
                        let segment_end = segment_starts
                            .get(segment_index + 1)
                            .map_or(end, |next| next.saturating_sub(1));
                        let frames = if segment_start == segment_end {
                            vec![segment_start]
                        } else {
                            vec![segment_start, segment_end]
                        };
                        let frame_list = frames
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(",");
                        let index = object_index;
                        object_index += 1;
                        manifest.push_str(&format!(
                            "\r\n[{index}]\r\nlayer={layer}\r\nframe={frame_list}\r\nname={object_name}\r\n",
                        ));
                        let position_easing =
                            aup2_easing_for_interval(clip, "position", segment_start, segment_end);
                        let rotation_easing =
                            aup2_easing_for_interval(clip, "rotation", segment_start, segment_end);
                        let scale_easing =
                            aup2_easing_for_interval(clip, "scale", segment_start, segment_end);
                        let anchor_easing =
                            aup2_easing_for_interval(clip, "anchor", segment_start, segment_end);
                        let opacity_easing =
                            aup2_easing_for_interval(clip, "opacity", segment_start, segment_end);
                        let x_value = aup2_scalar_parameter(
                            clip,
                            "position",
                            &frames,
                            0,
                            settings.width,
                            settings.height,
                            position_easing,
                        );
                        let y_value = aup2_scalar_parameter(
                            clip,
                            "position",
                            &frames,
                            1,
                            settings.width,
                            settings.height,
                            position_easing,
                        );
                        let rotation_value = aup2_scalar_parameter(
                            clip,
                            "rotation",
                            &frames,
                            0,
                            settings.width,
                            settings.height,
                            rotation_easing,
                        );
                        let anchor_x = aup2_scalar_parameter(
                            clip,
                            "anchor",
                            &frames,
                            0,
                            settings.width,
                            settings.height,
                            anchor_easing,
                        );
                        let anchor_y = aup2_scalar_parameter(
                            clip,
                            "anchor",
                            &frames,
                            1,
                            settings.width,
                            settings.height,
                            anchor_easing,
                        );
                        let scale_x = aup2_scalar_parameter(
                            clip,
                            "scale",
                            &frames,
                            0,
                            settings.width,
                            settings.height,
                            scale_easing,
                        );
                        let scale_y = aup2_scalar_parameter(
                            clip,
                            "scale",
                            &frames,
                            1,
                            settings.width,
                            settings.height,
                            scale_easing,
                        );
                        let rotate_x = aup2_flip_parameter(clip, &frames, 1, scale_easing);
                        let rotate_y = aup2_flip_parameter(clip, &frames, 0, scale_easing);
                        let opacity_value = aup2_opacity_parameter(clip, &frames, opacity_easing);
                        manifest.push_str(&format!(
                            "[{index}.0]\r\neffect.name=画像ファイル\r\nファイル=assets/{asset_id}.png\r\n表示番号=0\r\n連番ファイル=0\r\n\r\n[{index}.1]\r\neffect.name=標準描画\r\nX={x_value}\r\nY={y_value}\r\nZ=0.00\r\n中心X={anchor_x}\r\n中心Y={anchor_y}\r\n中心Z=0.00\r\nX軸回転={rotate_x}\r\nY軸回転={rotate_y}\r\nZ軸回転={rotation_value}\r\n拡大率=100.000\r\n縦横比=0.000\r\n透明度={opacity_value}\r\n合成モード=通常\r\n\r\n[{index}.2]\r\neffect.name=リサイズ\r\n拡大率=100.000\r\nX={scale_x}\r\nY={scale_y}\r\n補間なし=0\r\nピクセル数でサイズ指定=0\r\n",
                        ));
                    }
                }
                crate::app::clip::ClipContent::Audio {
                    asset_id,
                    start_frame,
                } => {
                    let index = object_index;
                    object_index += 1;
                    let frame_list = format!("{},{}", clip.metadata.start, end);
                    manifest.push_str(&format!(
                        "\r\n[{index}]\r\nlayer={layer}\r\nframe={frame_list}\r\nname={object_name}\r\n",
                    ));
                    let asset = composition.assets.get(asset_id).ok_or_else(|| {
                        js_error(format!("Clip references missing asset {asset_id}"))
                    })?;
                    let Asset::Audio(data) = asset else {
                        return Err(js_error("Audio clip references non-audio asset"));
                    };
                    if data.is_empty() {
                        return Err(js_error(format!("Audio asset {asset_id} is empty")));
                    }
                    if written_assets.insert(*asset_id) {
                        archive
                            .start_file(format!("assets/{asset_id}.wav"), options)
                            .map_err(js_error)?;
                        archive.write_all(data).map_err(js_error)?;
                    }
                    let source_start = *start_frame as f64 / settings.frame_rate as f64;
                    let source_end =
                        source_start + clip.metadata.duration as f64 / settings.frame_rate as f64;
                    manifest.push_str(&format!("[{index}.0]\r\neffect.name=音声ファイル\r\n再生位置={source_start:.3},{source_end:.3},再生範囲,0\r\n再生速度=100.00\r\nファイル=assets/{asset_id}.wav\r\nループ再生=0\r\n\r\n[{index}.1]\r\neffect.name=音声再生\r\n音量=100.00\r\n左右=0.00\r\n"));
                }
            }
        }
        archive
            .start_file("project.aup2", options)
            .map_err(js_error)?;
        archive.write_all(manifest.as_bytes()).map_err(js_error)?;
        Ok(archive.finish().map_err(js_error)?.into_inner())
    }

    pub fn export_project(&self) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| js_error("No project is open"))?;
        let composition = project.composition();
        // Do not serialize the whole composition: serde_json would expand every
        // binary asset into a JSON number array before the archive is written.
        let mut manifest = serde_json::json!({
            "settings": serde_json::to_value(&composition.settings).map_err(js_error)?,
            "clips": serde_json::to_value(&composition.clips).map_err(js_error)?,
            "layers": serde_json::to_value(&composition.layers).map_err(js_error)?,
        });
        let manifest_name = composition_manifest_name(&composition.name);
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        archive
            .add_directory("assets/", options)
            .map_err(js_error)?;
        let referenced_assets: Vec<(String, String)> = manifest["clips"]
            .as_array()
            .ok_or_else(|| js_error("Composition clips are invalid"))?
            .iter()
            .filter(|clip| clip["content"]["type"].as_str() != Some("group"))
            .map(|clip| {
                let asset_id = clip["content"]["asset_id"]
                    .as_str()
                    .ok_or_else(|| js_error("Clip asset ID is missing"))?
                    .to_string();
                let asset_type = clip["content"]["type"]
                    .as_str()
                    .ok_or_else(|| js_error("Clip content type is missing"))?
                    .to_string();
                Ok((asset_id, asset_type))
            })
            .collect::<Result<_, wasm_bindgen::JsValue>>()?;
        for (asset_id, asset_type) in referenced_assets {
            let parsed_asset_id = AssetId::parse_str(&asset_id).map_err(js_error)?;
            let asset = composition
                .assets
                .get(&parsed_asset_id)
                .ok_or_else(|| js_error(format!("Clip references missing asset {asset_id}")))?;
            let actual_type = match asset {
                Asset::Image(_) => "image",
                Asset::Audio(_) => "audio",
            };
            if actual_type != asset_type {
                return Err(js_error(format!(
                    "Clip references asset {asset_id} with the wrong content type"
                )));
            }
        }
        for (id, asset) in &composition.assets {
            match asset {
                Asset::Image(image) => {
                    archive
                        .start_file(format!("assets/{id}.png"), options)
                        .map_err(js_error)?;
                    {
                        let mut encoder =
                            png::Encoder::new(&mut archive, image.width, image.height);
                        encoder.set_color(png::ColorType::Rgba);
                        encoder.set_depth(png::BitDepth::Eight);
                        let mut writer = encoder.write_header().map_err(js_error)?;
                        writer.write_image_data(&image.data).map_err(js_error)?;
                    }
                }
                Asset::Audio(audio_data) => {
                    if audio_data.is_empty() {
                        return Err(js_error(format!("Audio asset {id} is empty")));
                    }
                    archive
                        .start_file(format!("assets/{id}.wav"), options)
                        .map_err(js_error)?;
                    archive.write_all(audio_data).map_err(js_error)?;
                }
            }
        }

        // The composition starts with many unused placeholder layers. Keep layers
        // referenced by clips and any layers whose visibility/lock state changed.
        let clips = manifest["clips"]
            .as_array()
            .ok_or_else(|| js_error("Composition clips are invalid"))?;
        let used_layer_ids: Vec<String> = clips
            .iter()
            .filter_map(|clip| clip["metadata"]["layer_id"].as_str().map(str::to_owned))
            .collect();
        let layers = manifest["layers"]
            .as_array_mut()
            .ok_or_else(|| js_error("Composition layers are invalid"))?;
        let last_needed = layers
            .iter()
            .enumerate()
            .filter(|(index, layer)| {
                layer["id"]
                    .as_str()
                    .is_some_and(|id| used_layer_ids.iter().any(|used| used == id))
                    || layer["visible"].as_bool() == Some(false)
                    || layer["locked"].as_bool() == Some(true)
                    || layer["name"]
                        .as_str()
                        .is_some_and(|name| name != format!("Layer {}", index + 1))
            })
            .map(|(index, _)| index)
            .max()
            .unwrap_or(0);
        layers.truncate(last_needed + 1);
        manifest["layers"] = serde_json::Value::Array(
            layers
                .iter()
                .map(|layer| {
                    let mut layer = layer.clone();
                    if layer["visible"].as_bool() == Some(true) {
                        layer.as_object_mut().unwrap().remove("visible");
                    }
                    if layer["locked"].as_bool() == Some(false) {
                        layer.as_object_mut().unwrap().remove("locked");
                    }
                    layer
                })
                .collect(),
        );
        omit_default_values(&mut manifest);
        let ordered_manifest = OrderedCompositionManifest {
            settings: &manifest["settings"],
            clips: &manifest["clips"],
            layers: &manifest["layers"],
        };

        archive
            .start_file(&manifest_name, options)
            .map_err(js_error)?;
        archive
            .write_all(&serde_json::to_vec_pretty(&ordered_manifest).map_err(js_error)?)
            .map_err(js_error)?;
        Ok(archive.finish().map_err(js_error)?.into_inner())
    }

    pub fn import_project(&mut self, data: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
        let mut archive = ZipArchive::new(Cursor::new(data)).map_err(js_error)?;
        let mut manifest_bytes = Vec::new();
        let manifest_index = (0..archive.len())
            .find(|&index| {
                archive
                    .by_index(index)
                    .is_ok_and(|file| file.name() == "main.json")
            })
            .or_else(|| {
                (0..archive.len()).find(|&index| {
                    archive
                        .by_index(index)
                        .is_ok_and(|file| file.name().ends_with(".json"))
                })
            })
            .ok_or_else(|| js_error("Project manifest JSON is missing"))?;
        let manifest_file_name = {
            let mut file = archive.by_index(manifest_index).map_err(js_error)?;
            let name = file.name().to_string();
            file.read_to_end(&mut manifest_bytes).map_err(js_error)?;
            name
        };
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&manifest_bytes).map_err(js_error)?;
        let composition_name = manifest_file_name
            .rsplit('/')
            .next()
            .unwrap_or(&manifest_file_name)
            .strip_suffix(".json")
            .unwrap_or("main");
        manifest["name"] = serde_json::Value::String(composition_name.to_string());
        let mut assets: HashMap<AssetId, Asset> = HashMap::new();
        let clips = manifest["clips"]
            .as_array_mut()
            .ok_or_else(|| js_error("Composition clips are invalid"))?;
        for clip in clips {
            if clip.get("content").is_none() {
                let clip_type = clip.get("clip_type").and_then(serde_json::Value::as_str);
                let clip_type = if clip_type == Some("audio") {
                    "audio"
                } else {
                    "image"
                };
                let mut content = serde_json::Map::new();
                content.insert(
                    "type".to_string(),
                    serde_json::Value::String(clip_type.to_string()),
                );
                if clip_type == "audio" {
                    let clip_id = clip["metadata"]["id"]
                        .as_str()
                        .ok_or_else(|| js_error("Audio clip ID is missing"))?;
                    content.insert(
                        "asset_id".to_string(),
                        serde_json::Value::String(clip_id.to_string()),
                    );
                    if let Some(data) = clip
                        .as_object_mut()
                        .and_then(|clip| clip.remove("audio_data"))
                    {
                        content.insert("data".to_string(), data);
                    }
                } else {
                    let metadata = clip
                        .get_mut("metadata")
                        .and_then(serde_json::Value::as_object_mut)
                        .ok_or_else(|| js_error("Clip metadata is invalid"))?;
                    let asset_id = metadata
                        .remove("asset_id")
                        .ok_or_else(|| js_error("Clip asset ID is missing"))?;
                    content.insert("asset_id".to_string(), asset_id);
                    if let Some(alpha_locked) = metadata
                        .remove("alpha_locked")
                        .filter(|value| *value != false)
                    {
                        content.insert("alpha_locked".to_string(), alpha_locked);
                    }
                }
                if let Some(clip) = clip.as_object_mut() {
                    clip.remove("clip_type");
                    clip.insert("content".to_string(), serde_json::Value::Object(content));
                }
            }
            if clip["content"]["type"].as_str() == Some("audio") {
                let clip_id = clip["metadata"]["id"]
                    .as_str()
                    .ok_or_else(|| js_error("Audio clip ID is missing"))?
                    .to_string();
                let metadata = clip
                    .get_mut("metadata")
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or_else(|| js_error("Clip metadata is invalid"))?;
                metadata.remove("opacity");
                metadata.remove("blend_mode");
                let content = clip
                    .get_mut("content")
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or_else(|| js_error("Audio clip is invalid"))?;
                let asset_id = content
                    .get("asset_id")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or(clip_id.clone());
                content.insert(
                    "asset_id".to_string(),
                    serde_json::Value::String(asset_id.clone()),
                );
                let data = content.remove("data");
                content.remove("opacity");
                content.remove("blend_mode");
                let asset_key = asset_id.parse::<AssetId>().map_err(js_error)?;
                if let std::collections::hash_map::Entry::Vacant(e) = assets.entry(asset_key) {
                    let audio_data = if let Some(data) = data {
                        serde_json::from_value::<Vec<u8>>(data).map_err(js_error)?
                    } else {
                        let mut audio_data = Vec::new();
                        archive
                            .by_name(&format!("assets/{asset_id}.wav"))
                            .map_err(js_error)?
                            .read_to_end(&mut audio_data)
                            .map_err(js_error)?;
                        audio_data
                    };
                    e.insert(Asset::Audio(audio_data));
                }
                continue;
            }
            if clip["content"]["type"].as_str() == Some("group") {
                continue;
            }
            let metadata = clip
                .get_mut("metadata")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| js_error("Clip metadata is invalid"))?;
            let legacy_opacity = metadata.remove("opacity");
            let legacy_blend_mode = metadata.remove("blend_mode");
            let content = clip
                .get_mut("content")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or_else(|| js_error("Image clip content is invalid"))?;
            if let Some(opacity) = legacy_opacity {
                content.entry("opacity".to_string()).or_insert(opacity);
            }
            if let Some(blend_mode) = legacy_blend_mode {
                content
                    .entry("blend_mode".to_string())
                    .or_insert(blend_mode);
            }
            let metadata = clip
                .get("content")
                .and_then(serde_json::Value::as_object)
                .ok_or_else(|| js_error("Clip metadata is invalid"))?;
            let id = metadata
                .get("asset_id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| js_error("Clip asset ID is missing"))?;
            let asset_key = id.parse::<AssetId>().map_err(js_error)?;
            if assets.contains_key(&asset_key) {
                continue;
            }
            let png_file = archive
                .by_name(&format!("assets/{id}.png"))
                .map_err(js_error)?;
            let mut decoder = png::Decoder::new(png_file);
            decoder.set_transformations(png::Transformations::EXPAND);
            let mut reader = decoder.read_info().map_err(js_error)?;
            let palette = reader.info().palette.clone();
            let transparency = reader.info().trns.clone();
            let mut decoded = vec![0; reader.output_buffer_size()];
            let info = reader.next_frame(&mut decoded).map_err(js_error)?;
            decoded.truncate(info.buffer_size());
            let pixels = to_rgba(
                decoded,
                info.color_type,
                palette.as_deref(),
                transparency.as_deref(),
            )?;
            assets.insert(
                asset_key,
                Asset::Image(Image {
                    data: pixels,
                    width: info.width,
                    height: info.height,
                }),
            );
        }
        manifest["assets"] = serde_json::json!({});
        let project_value = serde_json::json!({"title": "Untitled", "compositions": [manifest]});
        let mut project: Project = serde_json::from_value(project_value).map_err(js_error)?;
        project.composition_mut().assets = assets;
        for composition in &mut project.compositions {
            composition.ensure_layers().map_err(js_error)?;
            composition.hydrate_asset_views().map_err(js_error)?;
        }
        self.project = Some(project);
        self.action_manager = crate::app::action_manager::ActionManager::new();
        self.gpu_renderer = None;
        Ok(())
    }
}

fn aup2_property_is_animated(clip: &crate::app::clip::Clip, property: &str) -> bool {
    let end = clip
        .metadata
        .start
        .saturating_add(clip.metadata.duration.saturating_sub(1));
    clip.keyframes.iter().any(|key| {
        key.property == property
            && !key.preview
            && key.frame >= clip.metadata.start
            && key.frame <= end
    })
}

fn aup2_scalar_at(clip: &crate::app::clip::Clip, property: &str, frame: u32) -> f32 {
    use crate::app::clip::ClipKeyframeValue;

    let base = match property {
        "rotation" => clip.transform.rotation,
        "opacity" => clip.image_opacity().unwrap_or(1.0),
        _ => 0.0,
    };
    let mut keys: Vec<_> = clip
        .keyframes
        .iter()
        .filter(|key| key.property == property && !key.preview)
        .collect();
    keys.sort_by_key(|key| key.frame);
    let value = |key: &crate::app::clip::ClipKeyframe| match &key.value {
        ClipKeyframeValue::Scalar(value) => *value,
        ClipKeyframeValue::Pair((value, _)) => *value,
    };
    let before = keys.iter().rev().find(|key| key.frame <= frame).copied();
    let after = keys.iter().find(|key| key.frame >= frame).copied();
    let result = match (before, after) {
        (Some(a), Some(b)) if a.frame != b.frame => {
            let t = crate::app::clip::ease(
                (frame - a.frame) as f32 / (b.frame - a.frame) as f32,
                a.easing,
            );
            value(a) + (value(b) - value(a)) * t
        }
        (Some(key), _) | (_, Some(key)) => value(key),
        _ => base,
    };
    if property == "opacity" {
        result.clamp(0.0, 1.0)
    } else {
        result
    }
}

fn aup2_pair_at(clip: &crate::app::clip::Clip, property: &str, frame: u32) -> (f32, f32) {
    use crate::app::clip::ClipKeyframeValue;

    let base = match property {
        "position" => clip.transform.position,
        "scale" => clip.transform.scale,
        "anchor" => clip.transform.anchor,
        _ => (0.0, 0.0),
    };
    let mut keys: Vec<_> = clip
        .keyframes
        .iter()
        .filter(|key| key.property == property && !key.preview)
        .collect();
    keys.sort_by_key(|key| key.frame);
    let value = |key: &crate::app::clip::ClipKeyframe| match &key.value {
        ClipKeyframeValue::Scalar(value) => (*value, *value),
        ClipKeyframeValue::Pair(value) => *value,
    };
    let before = keys.iter().rev().find(|key| key.frame <= frame).copied();
    let after = keys.iter().find(|key| key.frame >= frame).copied();
    match (before, after) {
        (Some(a), Some(b)) if a.frame != b.frame => {
            let t = crate::app::clip::ease(
                (frame - a.frame) as f32 / (b.frame - a.frame) as f32,
                a.easing,
            );
            let (ax, ay) = value(a);
            let (bx, by) = value(b);
            (ax + (bx - ax) * t, ay + (by - ay) * t)
        }
        (Some(key), _) | (_, Some(key)) => value(key),
        _ => base,
    }
}

fn aup2_easing_for_interval(
    clip: &crate::app::clip::Clip,
    property: &str,
    start_frame: u32,
    end_frame: u32,
) -> Option<[f32; 4]> {
    if start_frame >= end_frame {
        return None;
    }

    let mut keys: Vec<_> = clip
        .keyframes
        .iter()
        .filter(|key| key.property == property && !key.preview)
        .collect();
    keys.sort_by_key(|key| key.frame);
    let before = keys.iter().rev().find(|key| key.frame <= start_frame)?;
    let after = keys.iter().find(|key| key.frame > start_frame)?;
    let [x1, y1, x2, y2] = before.easing?;
    if [x1, y1, x2, y2] == [0.0, 0.0, 1.0, 1.0] {
        return None;
    }

    let duration = (after.frame - before.frame) as f64;
    let t0 = (start_frame - before.frame) as f64 / duration;
    let t1 = (end_frame - before.frame) as f64 / duration;
    if t0 >= t1 || t1 > 1.0 {
        return None;
    }

    let controls = [
        (0.0, 0.0),
        (x1 as f64, y1 as f64),
        (x2 as f64, y2 as f64),
        (1.0, 1.0),
    ];
    let u0 = aup2_bezier_parameter_for_x(controls, t0);
    let u1 = aup2_bezier_parameter_for_x(controls, t1);
    let p0 = aup2_bezier_point(controls, u0);
    let p3 = aup2_bezier_point(controls, u1);
    let p0_tangent = aup2_bezier_tangent(controls, u0);
    let p3_tangent = aup2_bezier_tangent(controls, u1);
    let parameter_span = u1 - u0;
    let p1 = (
        p0.0 + p0_tangent.0 * parameter_span / 3.0,
        p0.1 + p0_tangent.1 * parameter_span / 3.0,
    );
    let p2 = (
        p3.0 - p3_tangent.0 * parameter_span / 3.0,
        p3.1 - p3_tangent.1 * parameter_span / 3.0,
    );
    let x_span = p3.0 - p0.0;
    let y_span = p3.1 - p0.1;
    if x_span.abs() < f64::EPSILON || y_span.abs() < f64::EPSILON {
        return None;
    }

    // AUP2 time-control uses value on X and time on Y. Swap the mointo
    // time/value controls; handles on the ending node point back from (1, 1).
    Some([
        ((p1.1 - p0.1) / y_span) as f32,
        ((p1.0 - p0.0) / x_span) as f32,
        ((p3.1 - p2.1) / y_span) as f32,
        ((p3.0 - p2.0) / x_span) as f32,
    ])
}

fn aup2_bezier_point(controls: [(f64, f64); 4], t: f64) -> (f64, f64) {
    let inverse = 1.0 - t;
    let a = inverse * inverse * inverse;
    let b = 3.0 * inverse * inverse * t;
    let c = 3.0 * inverse * t * t;
    let d = t * t * t;
    (
        a * controls[0].0 + b * controls[1].0 + c * controls[2].0 + d * controls[3].0,
        a * controls[0].1 + b * controls[1].1 + c * controls[2].1 + d * controls[3].1,
    )
}

fn aup2_bezier_tangent(controls: [(f64, f64); 4], t: f64) -> (f64, f64) {
    let inverse = 1.0 - t;
    let a = 3.0 * inverse * inverse;
    let b = 6.0 * inverse * t;
    let c = 3.0 * t * t;
    (
        a * (controls[1].0 - controls[0].0)
            + b * (controls[2].0 - controls[1].0)
            + c * (controls[3].0 - controls[2].0),
        a * (controls[1].1 - controls[0].1)
            + b * (controls[2].1 - controls[1].1)
            + c * (controls[3].1 - controls[2].1),
    )
}

fn aup2_bezier_parameter_for_x(controls: [(f64, f64); 4], x: f64) -> f64 {
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..32 {
        let middle = (low + high) / 2.0;
        if aup2_bezier_point(controls, middle).0 < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) / 2.0
}

fn aup2_parameter(
    clip: &crate::app::clip::Clip,
    property: &str,
    frames: &[u32],
    easing: Option<[f32; 4]>,
    mut value_at: impl FnMut(u32) -> f32,
) -> String {
    if aup2_property_is_animated(clip, property) {
        let values = frames
            .iter()
            .map(|frame| format!("{:.2}", value_at(*frame)))
            .collect::<Vec<_>>()
            .join(",");
        if frames.len() < 2 {
            values
        } else if let Some([start_x, start_y, end_x, end_y]) = easing {
            format!("{values},直線移動(時間制御),0|{start_x:.6},{start_y:.6},{end_x:.6},{end_y:.6}")
        } else {
            format!("{values},直線移動,0")
        }
    } else {
        format!("{:.2}", value_at(clip.metadata.start))
    }
}

fn aup2_scalar_parameter(
    clip: &crate::app::clip::Clip,
    property: &str,
    frames: &[u32],
    axis: usize,
    width: u32,
    height: u32,
    easing: Option<[f32; 4]>,
) -> String {
    aup2_parameter(clip, property, frames, easing, |frame| {
        if matches!(property, "position" | "scale" | "anchor") {
            let pair = aup2_pair_at(clip, property, frame);
            let value = if axis == 0 { pair.0 } else { pair.1 };
            match property {
                "scale" => value.abs() * 100.0,
                "anchor" => {
                    let dimension = (if axis == 0 { width } else { height }) as f32;
                    (value - 0.5) * dimension
                }
                _ => value,
            }
        } else {
            aup2_scalar_at(clip, property, frame)
        }
    })
}

fn aup2_flip_parameter(
    clip: &crate::app::clip::Clip,
    frames: &[u32],
    axis: usize,
    easing: Option<[f32; 4]>,
) -> String {
    aup2_parameter(clip, "scale", frames, easing, |frame| {
        let scale = aup2_pair_at(clip, "scale", frame);
        let value = if axis == 0 { scale.0 } else { scale.1 };
        if value < 0.0 {
            180.0
        } else {
            0.0
        }
    })
}

fn aup2_opacity_parameter(
    clip: &crate::app::clip::Clip,
    frames: &[u32],
    easing: Option<[f32; 4]>,
) -> String {
    aup2_parameter(clip, "opacity", frames, easing, |frame| {
        (1.0 - aup2_scalar_at(clip, "opacity", frame)) * 100.0
    })
}

fn aup2_object_name(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn composition_manifest_name(name: &str) -> String {
    let safe_name: String = name
        .chars()
        .map(|character| {
            if character.is_control() || r#"<>:"/\|?*"#.contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    let safe_name = safe_name.trim_matches([' ', '.']);
    if safe_name.is_empty() {
        "main.json".to_string()
    } else {
        format!("{safe_name}.json")
    }
}

fn omit_default_values(value: &mut serde_json::Value) {
    let Some(composition) = value.as_object_mut() else {
        return;
    };
    if let Some(clips) = composition
        .get_mut("clips")
        .and_then(serde_json::Value::as_array_mut)
    {
        for clip in clips {
            if let Some(metadata) = clip
                .get_mut("metadata")
                .and_then(serde_json::Value::as_object_mut)
            {
                for key in ["hidden", "alpha_locked", "locked"] {
                    if metadata.get(key).and_then(serde_json::Value::as_bool) == Some(false) {
                        metadata.remove(key);
                    }
                }
                if metadata.get("name").and_then(serde_json::Value::as_str) == Some("Clip") {
                    metadata.remove("name");
                }
            }
            if let Some(content) = clip
                .get_mut("content")
                .and_then(serde_json::Value::as_object_mut)
            {
                if content
                    .get("alpha_locked")
                    .and_then(serde_json::Value::as_bool)
                    == Some(false)
                {
                    content.remove("alpha_locked");
                }
                if content.get("opacity").and_then(serde_json::Value::as_f64) == Some(1.0) {
                    content.remove("opacity");
                }
                if content
                    .get("blend_mode")
                    .and_then(serde_json::Value::as_str)
                    == Some("normal")
                {
                    content.remove("blend_mode");
                }
            }
            if let Some(transform) = clip
                .get_mut("transform")
                .and_then(serde_json::Value::as_object_mut)
            {
                if transform.get("position") == Some(&serde_json::json!([0.0, 0.0])) {
                    transform.remove("position");
                }
                if transform
                    .get("rotation")
                    .and_then(serde_json::Value::as_f64)
                    == Some(0.0)
                {
                    transform.remove("rotation");
                }
                if transform.get("scale") == Some(&serde_json::json!([1.0, 1.0])) {
                    transform.remove("scale");
                }
                if transform.get("anchor") == Some(&serde_json::json!([0.5, 0.5])) {
                    transform.remove("anchor");
                }
            }
        }
    }
}

fn js_error(error: impl std::fmt::Display) -> wasm_bindgen::JsValue {
    wasm_bindgen::JsValue::from_str(&error.to_string())
}

fn to_rgba(
    data: Vec<u8>,
    color: png::ColorType,
    palette: Option<&[u8]>,
    transparency: Option<&[u8]>,
) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    if color == png::ColorType::Rgba {
        return Ok(data);
    }

    let channels = match color {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => 1,
    };
    let mut rgba = Vec::with_capacity(data.len() / channels * 4);
    for pixel in data.chunks_exact(channels) {
        let (r, g, b, a) = match color {
            png::ColorType::Rgba => (pixel[0], pixel[1], pixel[2], pixel[3]),
            png::ColorType::Rgb => (pixel[0], pixel[1], pixel[2], 255),
            png::ColorType::GrayscaleAlpha => (pixel[0], pixel[0], pixel[0], pixel[1]),
            png::ColorType::Grayscale => (pixel[0], pixel[0], pixel[0], 255),
            png::ColorType::Indexed => {
                let index = pixel[0] as usize;
                let palette = palette.ok_or_else(|| js_error("Indexed PNG palette is missing"))?;
                let palette_offset = index * 3;
                if palette_offset + 2 >= palette.len() {
                    return Err(js_error("Indexed PNG palette index is invalid"));
                }
                (
                    palette[palette_offset],
                    palette[palette_offset + 1],
                    palette[palette_offset + 2],
                    transparency
                        .and_then(|alpha| alpha.get(index))
                        .copied()
                        .unwrap_or(255),
                )
            }
        };
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    Ok(rgba)
}
