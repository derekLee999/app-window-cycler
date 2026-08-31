import { environment, showHUD } from "@raycast/api";
import { execFile } from "node:child_process";
import { join } from "node:path";

export type CycleDirection = "next" | "previous";

type CycleStatus = "OK" | "NO_FRONT_APP" | "NO_OTHER_WINDOW" | "FOREGROUND_DENIED" | "ACCESSIBILITY_DENIED" | "FAILED";

interface CycleResult {
  status: CycleStatus;
  message?: string;
}

const HELPER_BINARIES = {
  darwin: "app-window-cycler",
  win32: "app-window-cycler.exe",
} as const;

type SupportedPlatform = keyof typeof HELPER_BINARIES;

export async function cycleAppWindow(direction: CycleDirection): Promise<void> {
  try {
    const result = await runCycle(direction);
    if (result.status !== "OK") {
      await showHUD(messageForResult(result));
    }
  } catch (error) {
    console.error("Failed to cycle application window", error);
    await showHUD(messageForError(error));
  }
}

async function runCycle(direction: CycleDirection): Promise<CycleResult> {
  const platform = process.platform;
  if (platform !== "darwin" && platform !== "win32") {
    throw new Error("App Window Cycler supports macOS and Windows only.");
  }

  const helperPath = join(environment.assetsPath, HELPER_BINARIES[platform as SupportedPlatform]);
  const { stdout, stderr } = await executeHelper(helperPath, direction);
  if (stderr.trim()) {
    console.warn(`Window helper reported: ${stderr.trim()}`);
  }
  const jsonLine = stdout.trim().split(/\r?\n/).at(-1);

  if (!jsonLine) {
    throw new Error(stderr.trim() || "The window helper returned no result.");
  }

  return JSON.parse(jsonLine) as CycleResult;
}

function executeHelper(helperPath: string, direction: CycleDirection): Promise<{ stdout: string; stderr: string }> {
  return new Promise((resolve, reject) => {
    execFile(
      helperPath,
      [direction],
      { encoding: "utf8", timeout: 2_000, windowsHide: true },
      (error, stdout, stderr) => {
        if (error) {
          reject(new Error(stderr.trim() || error.message));
          return;
        }

        resolve({ stdout, stderr });
      },
    );
  });
}

function messageForResult(result: CycleResult): string {
  switch (result.status) {
    case "NO_FRONT_APP":
      return "No active application window found";
    case "NO_OTHER_WINDOW":
      return "No other window in this application";
    case "FOREGROUND_DENIED":
      return result.message
        ? `The system blocked this app from taking focus (${result.message})`
        : "The system blocked this app from taking focus";
    case "ACCESSIBILITY_DENIED":
      return "Grant Raycast Accessibility access in System Settings";
    default:
      return result.message ? `Could not switch window: ${result.message}` : "Could not switch application window";
  }
}

function messageForError(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return `Could not switch application window: ${message}`;
}
