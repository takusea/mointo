import { useState } from "react";
import Card from "~/components/Card";
import CurveEditor from "~/components/CurveEditor";
import Dialog from "~/components/Dialog";
import LabeledControl from "~/components/LabeledControl";
import Slider from "~/components/Slider";
import Switch from "~/components/Switch";
import { useI18n } from "~/features/i18n/useI18n";
import { getPressureCurvePath } from "./pressureCurve";
import { useTool } from "./useTool";

type Props = {
	open: boolean;
	onOpenChange: (open: boolean) => void;
};

const CURVE_VIEWBOX = 240;

const InputSettingsDialog = (props: Props) => {
	const { t } = useI18n();
	const tool = useTool();
	const [draggingPoint, setDraggingPoint] = useState<number | null>(null);
	const pointRemovalMargin = 0.12;

	const updatePoint = (event: React.PointerEvent<SVGSVGElement>) => {
		if (draggingPoint == null) return;
		const rect = event.currentTarget.getBoundingClientRect();
		const rawX = (event.clientX - rect.left) / rect.width;
		const rawY = (event.clientY - rect.top) / rect.height;
		if (
			(rawX < -pointRemovalMargin ||
				rawX > 1 + pointRemovalMargin ||
				rawY < -pointRemovalMargin ||
				rawY > 1 + pointRemovalMargin) &&
			draggingPoint > 0 &&
			draggingPoint < tool.pressureCurve.length - 1
		) {
			tool.setPressureCurve(
				tool.pressureCurve.filter((_, index) => index !== draggingPoint),
			);
			setDraggingPoint(null);
			return;
		}

		const curve = tool.pressureCurve.map((point) => [...point]) as [
			number,
			number,
		][];
		const x =
			draggingPoint === 0
				? 0
				: draggingPoint === curve.length - 1
					? 1
					: Math.max(
							curve[draggingPoint - 1][0] + 0.01,
							Math.min(curve[draggingPoint + 1][0] - 0.01, rawX),
						);
		const y = 1 - Math.max(0, Math.min(1, rawY));
		curve[draggingPoint] = [x, y];
		tool.setPressureCurve(curve);
	};

	const addPoint = (event: React.PointerEvent<SVGSVGElement>) => {
		if ((event.target as Element).tagName === "circle") return;
		const rect = event.currentTarget.getBoundingClientRect();
		const x = Math.max(
			0,
			Math.min(1, (event.clientX - rect.left) / rect.width),
		);
		const y =
			1 - Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
		const curve = [...tool.pressureCurve];
		const next = curve.findIndex(([pointX]) => pointX >= x);
		if (
			next <= 0 ||
			Math.abs(curve[next][0] - x) < 0.01 ||
			Math.abs(curve[next - 1][0] - x) < 0.01
		) {
			return;
		}
		curve.splice(next, 0, [x, y]);
		tool.setPressureCurve(curve);
		setDraggingPoint(next);
		event.currentTarget.setPointerCapture(event.pointerId);
	};

	return (
		<Dialog
			{...props}
			title={t("dialog.input.title")}
			cancelText={t("common.close")}
		>
			<div className="flex flex-col gap-4">
				<section className="flex flex-col gap-2">
					<h3 className="font-bold">{t("dialog.input.stabilization")}</h3>
					<p className="text-foreground-muted">
						{t("dialog.input.stabilizationDescription")}
					</p>
					<Card size="small">
						<div className="px-2 py-1">
							<LabeledControl
								label={t("dialog.input.stabilizationLabel")}
								sideElement={<span>{tool.stabilization}%</span>}
							>
								<Slider
									id="inputStabilization"
									min={0}
									max={100}
									step={1}
									value={[tool.stabilization]}
									onValueChange={([value]) => tool.setStabilization(value)}
									aria-label={t("dialog.input.stabilizationLabel")}
								/>
							</LabeledControl>
						</div>
					</Card>
				</section>
				<section className="flex flex-col gap-2">
					<h3 className="font-bold">{t("dialog.input.pressure")}</h3>
					<Card size="small">
						<Switch
							id="inputPressure"
							label={t("dialog.input.pressureLabel")}
							checked={tool.pressureEnabled}
							onCheckedChange={tool.setPressureEnabled}
						/>
					</Card>
				</section>
				{tool.pressureEnabled && (
					<section className="flex flex-col gap-2">
						<h3 className="font-bold">{t("dialog.input.pressureCurve")}</h3>
						<p className="text-foreground-muted">
							{t("dialog.input.curveDescription")}
						</p>
						<Card size="small">
							<CurveEditor
								size={CURVE_VIEWBOX}
								ariaLabel={t("dialog.input.pressureCurve")}
								points={tool.pressureCurve}
								path={getPressureCurvePath(tool.pressureCurve, CURVE_VIEWBOX)}
								onCanvasPointerDown={addPoint}
								onPointerMove={updatePoint}
								onInteractionEnd={() => setDraggingPoint(null)}
								onPointPointerDown={(index) => setDraggingPoint(index)}
							/>
						</Card>
					</section>
				)}
			</div>
		</Dialog>
	);
};

export default InputSettingsDialog;
