"use client";
import type { ExampleProps } from "./props";
import { VolCubeSlice } from "@/components/finstack/models/components/vol-cube-slice/vol-cube-slice";
import { cubesMarket } from "../fixtures";
const cubes = cubesMarket;
export function Example({ width = 880 }: ExampleProps) {
  return (
    <VolCubeSlice
      cube={cubes.vol_cubes.find((cube) => cube.id !== "SHIFTED-BLACK")!}
      initialStrikes={[0.04, 0.045, 0.05, 0.055, 0.06]}
      initialConvention="normal"
      interpolationMode="vol"
      initialPriceAbsTol={1e-8}
      maxAbsReduction={10}
      colorDomains={{ normal: [0.003, 0.012], lognormal: [0.1, 0.7] }}
      width={width}
      height={360}
    />
  );
}
