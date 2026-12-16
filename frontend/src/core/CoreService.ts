import type { CompositionSettings } from "~/features/project/type";
import type { ClipMetadata, ClipProperties } from "~/lib/clip";
import type { LayerId, LayerState } from "~/lib/layer";
import type { Transform } from "~/lib/transform";
import init, { MointoCore } from "./wasm/mointo_wasm";

type WasmOperation<T> = (core: MointoCore) => T | PromiseLike<T>;

export type ToolPoint = {
	x: number;
	y: number;
	pressure: number;
};

export type ToolProperty = {
	name: string;
	value: unknown;
	min: number;
	max: number;
	step: number;
	unit?: string;
};

export type CoreSnapshot = {
	clips: ClipMetadata[];
	clipTransforms: Record<string, Transform>;
	clipKeyframes: Record<
		string,
		{
			frame: number;
			property: string;
			value: number | [number, number];
			easing?: [number, number, number, number] | null;
		}[]
	>;
	clipPreviewKeyframes: Record<
		string,
		{
			frame: number;
			property: string;
			value: number | [number, number];
			easing?: [number, number, number, number] | null;
		}[]
	>;
	clipPreviewOpacities: Record<string, number>;
	layers: LayerState[];
	compositionSettings: CompositionSettings | undefined;
	projectTitle: string | undefined;
	canUndo: boolean;
	canRedo: boolean;
	revision: number;
};

export class CoreService {
	private static wasmInitialization: ReturnType<typeof init> | undefined;

	private constructor(private readonly core: MointoCore) {}

	private readonly listeners = new Set<() => void>();
	private operationQueue: Promise<void> = Promise.resolve();
	private revision = 0;
	private hasClipPreview = false;
	private snapshot: CoreSnapshot = {
		clips: [],
		clipTransforms: {},
		clipKeyframes: {},
		clipPreviewKeyframes: {},
		clipPreviewOpacities: {},
		layers: [],
		compositionSettings: undefined,
		projectTitle: undefined,
		canUndo: false,
		canRedo: false,
		revision: 0,
	};

	static async create() {
		if (CoreService.wasmInitialization == null) {
			CoreService.wasmInitialization = init().catch((error: unknown) => {
				CoreService.wasmInitialization = undefined;
				throw error;
			});
		}
		await CoreService.wasmInitialization;
		return new CoreService(new MointoCore());
	}

	subscribe = (listener: () => void) => {
		this.listeners.add(listener);
		return () => {
			this.listeners.delete(listener);
		};
	};

	private notify() {
		const settings = this.readCompositionSettings();
		const clips = (this.core.get_clips() as ClipMetadata[] | undefined) ?? [];
		const layers = (this.core.get_layers() as LayerState[] | undefined) ?? [];
		this.revision += 1;
		this.snapshot = {
			clips,
			clipTransforms: Object.fromEntries(
				clips.flatMap((clip) => {
					const transform = this.core.get_clip_transform(clip.id);
					return transform === undefined
						? []
						: [[clip.id, transform as Transform] as const];
				}),
			),
			clipKeyframes: Object.fromEntries(
				clips.map((clip) => [
					clip.id,
					(
						(this.core.get_clip_keyframes(clip.id) as
							| {
									frame: number;
									property: string;
									value: number | [number, number];
									easing?: [number, number, number, number] | null;
									preview: boolean;
							  }[]
							| undefined) ?? []
					).filter((key) => !key.preview),
				]),
			),
			clipPreviewKeyframes: Object.fromEntries(
				clips.map((clip) => [
					clip.id,
					(
						(this.core.get_clip_keyframes(clip.id) as
							| {
									frame: number;
									property: string;
									value: number | [number, number];
									easing?: [number, number, number, number] | null;
									preview: boolean;
							  }[]
							| undefined) ?? []
					).filter((key) => key.preview),
				]),
			),
			clipPreviewOpacities: Object.fromEntries(
				clips.flatMap((clip) => {
					const opacity = this.core.get_clip_preview_opacity(clip.id);
					return opacity == null ? [] : [[clip.id, opacity] as const];
				}),
			),
			layers,
			compositionSettings: settings,
			projectTitle: this.core.get_project_title() ?? undefined,
			canUndo: this.core.can_undo(),
			canRedo: this.core.can_redo(),
			revision: this.revision,
		};
		for (const listener of this.listeners) listener();
	}

	getSnapshot = (): CoreSnapshot => this.snapshot;

	private enqueue<T>(
		operation: WasmOperation<T>,
		notify = false,
		signal?: AbortSignal,
	): Promise<T> {
		const result = this.operationQueue.then(async () => {
			if (signal?.aborted) {
				throw new DOMException("The operation was cancelled.", "AbortError");
			}
			const value = await operation(this.core);
			this.core.sync_clip_assets();
			if (notify) this.notify();
			return value;
		});
		this.operationQueue = result.then(
			() => undefined,
			() => undefined,
		);
		return result;
	}

	private readCompositionSettings(): CompositionSettings | undefined {
		if (this.core.width() == null) return;
		const settings = this.core.get_composition_settings() as {
			width: number;
			height: number;
			frame_rate: number;
			start_frame: number;
			end_frame: number;
		};
		return {
			width: settings.width,
			height: settings.height,
			frameRate: settings.frame_rate,
			startFrame: settings.start_frame,
			endFrame: settings.end_frame,
		};
	}

	createProject(title: string, settings: CompositionSettings) {
		return this.enqueue(
			(core) =>
				core.create_project({
					title,
					width: settings.width,
					height: settings.height,
					frame_rate: settings.frameRate,
					start_frame: settings.startFrame,
					end_frame: settings.endFrame,
				}),
			true,
		);
	}

	setCompositionSettings(settings: CompositionSettings) {
		return this.enqueue(
			(core) =>
				core.set_composition_settings({
					width: settings.width,
					height: settings.height,
					frame_rate: settings.frameRate,
					start_frame: settings.startFrame,
					end_frame: settings.endFrame,
				}),
			true,
		);
	}

	setProjectTitle(title: string) {
		return this.enqueue((core) => core.set_project_title(title), true);
	}

	closeProject() {
		return this.enqueue((core) => core.close_project(), true);
	}

	importProject(data: Uint8Array, signal?: AbortSignal) {
		return this.enqueue((core) => core.import_project(data), true, signal);
	}

	getCompositionSettings() {
		return this.enqueue((core) => {
			if (core.width() == null) return;
			const settings = core.get_composition_settings() as {
				width: number;
				height: number;
				frame_rate: number;
				start_frame: number;
				end_frame: number;
			};
			return {
				width: settings.width,
				height: settings.height,
				frameRate: settings.frame_rate,
				startFrame: settings.start_frame,
				endFrame: settings.end_frame,
			};
		});
	}

	exportProject(signal?: AbortSignal) {
		return this.enqueue((core) => core.export_project(), false, signal);
	}

	exportAup2(signal?: AbortSignal) {
		return this.enqueue((core) => core.export_aup2(), false, signal);
	}

	getClips() {
		return this.enqueue(
			(core) => (core.get_clips() as ClipMetadata[] | undefined) ?? [],
		);
	}

	addClip(start: number, layerId: LayerId) {
		return this.enqueue((core) => {
			core.add_clip(start, layerId);
			return (core.get_clips() as ClipMetadata[] | undefined) ?? [];
		}, true);
	}

	addGroupClip(start: number, layerId: LayerId) {
		return this.enqueue((core) => {
			core.add_group_clip(start, layerId);
			return (core.get_clips() as ClipMetadata[] | undefined) ?? [];
		}, true);
	}

	addClipWithSize(
		start: number,
		layerId: LayerId,
		width: number,
		height: number,
	) {
		return this.enqueue((core) => {
			core.add_clip_with_size(start, layerId, width, height);
			return (core.get_clips() as ClipMetadata[] | undefined) ?? [];
		}, true);
	}

	addAudioClip(
		start: number,
		layerId: LayerId,
		duration: number,
		data: Uint8Array,
		name: string,
	) {
		return this.enqueue((core) => {
			core.add_audio_clip(start, layerId, duration, data, name);
			return (core.get_clips() as ClipMetadata[] | undefined) ?? [];
		}, true);
	}

	getAudioClipData(id: string) {
		return this.enqueue((core) => core.get_audio_clip_data(id));
	}

	deleteClip(id: string) {
		return this.enqueue((core) => core.delete_clip(id), true);
	}

	linkClips(sourceId: string, targetId: string) {
		return this.enqueue((core) => core.link_clips(sourceId, targetId), true);
	}

	unlinkClip(id: string) {
		return this.enqueue((core) => core.unlink_clip(id), true);
	}

	getClipPixels(id: string) {
		return this.enqueue((core) => core.get_clip_pixels(id));
	}

	replaceClipPixels(id: string, pixels: Uint8ClampedArray) {
		return this.enqueue(
			(core) => core.replace_clip_pixels(id, new Uint8Array(pixels)),
			true,
		);
	}

	previewClipPixels(id: string, pixels: Uint8ClampedArray) {
		return this.enqueue(
			(core) => core.preview_clip_pixels(id, new Uint8Array(pixels)),
			true,
		);
	}

	moveClip(id: string, start: number, layerId: LayerId) {
		return this.enqueue((core) => core.move_clip(id, start, layerId), true);
	}

	changeClipDuration(id: string, duration: number) {
		return this.enqueue(
			(core) => core.change_clip_duration(id, duration),
			true,
		);
	}

	changeClipSize(id: string, width: number, height: number) {
		return this.enqueue((core) => core.set_clip_size(id, width, height), true);
	}

	changeClipName(id: string, name: string) {
		return this.enqueue((core) => core.set_clip_name(id, name), true);
	}

	changeClipProperties(id: string, properties: ClipProperties) {
		const wasmProperties: ClipProperties = {
			hidden: properties.hidden,
			locked: properties.locked,
		};
		if (properties.alpha_locked !== undefined)
			wasmProperties.alpha_locked = properties.alpha_locked;
		if (properties.opacity !== undefined)
			wasmProperties.opacity = properties.opacity;
		if (properties.blend_mode !== undefined)
			wasmProperties.blend_mode = properties.blend_mode;
		if (properties.audio_start_frame !== undefined)
			wasmProperties.audio_start_frame = properties.audio_start_frame;
		if (properties.group_depth !== undefined)
			wasmProperties.group_depth = properties.group_depth;
		return this.enqueue(
			(core) => core.set_clip_properties(id, wasmProperties),
			true,
		);
	}

	showLayer(layerId: LayerId) {
		return this.enqueue((core) => core.show_layer(layerId), true);
	}

	hideLayer(layerId: LayerId) {
		return this.enqueue((core) => core.hide_layer(layerId), true);
	}

	unlockLayer(layerId: LayerId) {
		return this.enqueue((core) => core.unlock_layer(layerId), true);
	}

	lockLayer(layerId: LayerId) {
		return this.enqueue((core) => core.lock_layer(layerId), true);
	}

	swapLayers(firstLayerId: LayerId, secondLayerId: LayerId) {
		return this.enqueue(
			(core) => core.swap_layers(firstLayerId, secondLayerId),
			true,
		);
	}

	undo() {
		return this.enqueue((core) => core.undo(), true);
	}

	redo() {
		return this.enqueue((core) => core.redo(), true);
	}

	canUndo() {
		return this.enqueue((core) => core.can_undo());
	}

	canRedo() {
		return this.enqueue((core) => core.can_redo());
	}

	beginDraw(clipId: string) {
		return this.enqueue((core) => core.begin_draw(clipId), true);
	}

	applyToolPoints(
		clipId: string,
		tool: string,
		points: ToolPoint[],
		color: Uint8Array,
		frame: number,
	) {
		return this.enqueue((core) => {
			if (points.length === 0) return;

			const packedPoints = new Float64Array(points.length * 3);
			for (let index = 0; index < points.length; index++) {
				const point = points[index];
				const offset = index * 3;
				packedPoints[offset] = point.x;
				packedPoints[offset + 1] = point.y;
				packedPoints[offset + 2] = point.pressure;
			}

			core.apply_tool_points(clipId, tool, packedPoints, color, frame);
		});
	}

	applyFillReference(
		clipId: string,
		x: number,
		y: number,
		referencePixels: Uint8ClampedArray,
		color: Uint8Array,
		frame: number,
	) {
		return this.enqueue(
			(core) =>
				core.apply_fill_reference(
					clipId,
					x,
					y,
					new Uint8Array(referencePixels),
					color,
					frame,
				),
			true,
		);
	}

	endDraw() {
		return this.enqueue((core) => core.end_draw(), true);
	}

	cancelDraw() {
		return this.enqueue((core) => core.cancel_draw(), true);
	}

	beginActionGroup() {
		return this.enqueue((core) => core.begin_action_group());
	}

	endActionGroup() {
		return this.enqueue((core) => core.end_action_group(), true);
	}

	getToolProperties(tool: string) {
		return this.enqueue((core) => {
			const properties = core.get_tool_properties(tool);
			if (properties === undefined) return;
			return properties as ToolProperty[];
		});
	}

	setToolProperty(tool: string, key: string, value: unknown) {
		return this.enqueue(
			(core) => core.set_tool_property(tool, key, value),
			true,
		);
	}

	updateClipTransform(id: string, transform: Transform) {
		return this.enqueue((core) => {
			core.set_clip_transform(id, {
				position: transform.position,
				scale: transform.scale,
				rotation: transform.rotation,
				anchor: transform.anchor,
			});
		}, true);
	}

	setClipKeyframe(
		id: string,
		frame: number,
		property: string,
		value: number | [number, number],
	) {
		return this.enqueue(
			(core) => core.set_clip_keyframe(id, frame, property, value),
			true,
		);
	}

	setClipKeyframeEasing(
		id: string,
		frame: number,
		property: string,
		curve: [number, number, number, number] | null,
	) {
		return this.enqueue(
			(core) => core.set_clip_keyframe_easing(id, frame, property, curve),
			true,
		);
	}

	setClipPreviewKeyframe(
		id: string,
		frame: number,
		property: string,
		value: number | [number, number],
	) {
		this.hasClipPreview = true;
		return this.enqueue(
			(core) => core.set_clip_preview_keyframe(id, frame, property, value),
			true,
		);
	}

	clearClipPreviewKeyframes() {
		if (!this.hasClipPreview) return Promise.resolve();
		this.hasClipPreview = false;
		return this.enqueue((core) => core.clear_clip_preview_keyframes(), true);
	}

	deleteClipKeyframe(id: string, frame: number, property: string) {
		return this.enqueue(
			(core) => core.delete_clip_keyframe(id, frame, property),
			true,
		);
	}

	moveClipKeyframe(
		id: string,
		fromFrame: number,
		toFrame: number,
		property: string,
	) {
		return this.enqueue(
			(core) => core.move_clip_keyframe(id, fromFrame, toFrame, property),
			true,
		);
	}

	renderFrame(frame: number) {
		return this.enqueue((core) => core.render_frame(frame));
	}

	renderLayerFrame(frame: number, layerId: LayerId) {
		return this.enqueue((core) => core.render_layer_frame(frame, layerId));
	}

	renderSelectedClips(clipIds: string[], frame: number) {
		return this.enqueue((core) => core.render_selected_clips(clipIds, frame));
	}

	renderFrameToCanvas(
		frame: number,
		canvas: HTMLCanvasElement,
		onionLayerId?: LayerId | null,
		onionOpacity = 40,
	) {
		return this.enqueue((core) =>
			onionLayerId == null
				? core.render_frame_to_canvas(frame, canvas)
				: core.render_frame_to_canvas_with_onion(
						frame,
						canvas,
						onionLayerId,
						onionOpacity / 100,
					),
		);
	}

	runOperation<T>(operation: WasmOperation<T>, notify = false) {
		return this.enqueue(operation, notify);
	}
}
