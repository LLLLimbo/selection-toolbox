import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Sidebar } from "../components/Sidebar";
import { APP_VERSION, formatVersionLabel } from "../lib/version";

const baseProps = {
  activeTab: "explore" as const,
  onSelectTab: vi.fn(),
  counts: { explore: 3, research: 1, history: 2, pools: 4 },
  health: null,
  onTriggerDxmSync: vi.fn().mockResolvedValue(undefined),
  onTriggerDriveBackup: vi.fn().mockResolvedValue(undefined),
  onOpenWizard: vi.fn(),
};

describe("Sidebar version display", () => {
  it("renders the injected canonical app version below 系统设置", () => {
    render(<Sidebar {...baseProps} />);

    const settingsBtn = screen.getByRole("button", { name: "系统设置" });
    const versionEl = screen.getByTestId("app-version");
    const expectedLabel = formatVersionLabel(APP_VERSION);

    expect(versionEl).toHaveTextContent(expectedLabel);
    expect(screen.getByText("当前版本")).toBeInTheDocument();
    expect(
      settingsBtn.compareDocumentPosition(versionEl) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
  });

  it("keeps the version visible when sidebar is collapsed", () => {
    render(<Sidebar {...baseProps} appVersion="0.2.1" />);

    fireEvent.click(screen.getByTitle("折叠侧栏"));

    expect(screen.queryByText("当前版本")).not.toBeInTheDocument();
    expect(screen.getByTestId("app-version")).toHaveTextContent("v0.2.1");
  });

  it("copies formatted version to clipboard when clicked", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    render(<Sidebar {...baseProps} appVersion="0.1.0" />);

    fireEvent.click(
      screen.getByRole("button", { name: /当前版本 v0\.1\.0/ })
    );

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("v0.1.0");
      expect(screen.getByText("已复制版本")).toBeInTheDocument();
    });
  });
});
