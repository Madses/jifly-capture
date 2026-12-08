import { describe, expect, it } from "vitest";
import { bigEnough, boxBetween, clock, toScreenPixels } from "./area";

const screen = { width: 1920, height: 1080 };

describe("boxBetween", () => {
  it("works whichever way you drag", () => {
    const box = { x: 10, y: 20, width: 90, height: 60 };
    expect(boxBetween({ x: 10, y: 20 }, { x: 100, y: 80 }, screen)).toEqual(box);
    expect(boxBetween({ x: 100, y: 80 }, { x: 10, y: 20 }, screen)).toEqual(box);
  });

  it("stays inside the screen", () => {
    expect(boxBetween({ x: -50, y: -5 }, { x: 3000, y: 2000 }, screen)).toEqual({
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
    });
  });
});

describe("bigEnough", () => {
  it("ignores clicks and thin slivers", () => {
    expect(bigEnough({ x: 0, y: 0, width: 3, height: 3 })).toBe(false);
    expect(bigEnough({ x: 0, y: 0, width: 200, height: 4 })).toBe(false);
    expect(bigEnough({ x: 0, y: 0, width: 40, height: 40 })).toBe(true);
  });
});

describe("toScreenPixels", () => {
  it("scales and keeps sides even", () => {
    expect(toScreenPixels({ x: 10.4, y: 5, width: 101, height: 51 }, 1.5)).toEqual({
      x: 16,
      y: 8,
      width: 152,
      height: 76,
    });
    expect(toScreenPixels({ x: 0, y: 0, width: 33, height: 33 }, 1)).toMatchObject({
      width: 32,
      height: 32,
    });
  });
});

describe("clock", () => {
  it("shows minutes and seconds", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(7.9)).toBe("0:07");
    expect(clock(65)).toBe("1:05");
  });
});
