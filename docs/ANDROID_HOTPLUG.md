# Android camera hotplug

Camera2 sessions can opt in with `CaptureRequest::builder().reconnect(ReconnectPolicy::hotplug())`.
The Android JNI adapter enables this policy for the resolved Camera2 backend. The core Rust API
remains opt-in, and other backends retain their existing behavior. There is no additional process,
IPC, frame copy or frame buffer in this implementation.

A disconnect clears the current frame and wakes the recovery task. Recovery closes the old
source, re-enumerates the native camera ID, reapplies backend options and waits for a fresh frame
in the new frame epoch before reporting Streaming. A silent frame stall also triggers recovery.
Retries are paced (fast initial retries, then the configured delay); hotplug has no attempt limit
because a cable can remain absent indefinitely. `close()`/Drop cancels recovery. Each first-frame
wait is bounded; native driver calls still depend on the platform completing them.

The original native ID must return. Do not silently fall back to a different camera or an old
index when a vendor HAL renumbers devices. Initial startup with no camera still returns the
normal startup/device-not-found error; this policy recovers an already-started session.

## USB insertion policy

Do not register a broad `USB_DEVICE_ATTACHED` Activity in an AAR or Camera2 host manifest.
Camera2 needs CAMERA permission and a camera exposed by the vendor HAL, not a direct UsbManager
connection. The diagnostic app and dish hosts no longer register such an Activity. If a customer
explicitly needs USB insertion to launch their app, they can opt into their own narrowly matched
attach Activity and choose its default handler through Android. That choice can introduce a
system chooser; it is independent of capture recovery.

Removing our handler cannot remove another installed app's handler. Inspect `adb shell dumpsys
usb` and the actual merged APK manifest, including old demo/flavor packages. An ordinary SDK
cannot silently change another app's USB association or suppress SystemUI's resolver.

Direct UVC still uses explicit UsbManager permission and an authorized file descriptor. That
permission can expire on physical disconnect; the host must obtain a fresh connection and
replace the old FD. Native Camera2 recovery must not be applied to an authorized USB FD.
The dish helper invalidates detached connections and ignores late permission callbacks after
close/backend switch. It does not auto-request USB access when a Camera2 device is reinserted.

Some Rockchip firmware restores `/dev/video*` after UVC closes without restoring the external
Camera2 provider entry. This is a separate UVC-to-Camera2 handoff limitation: do not claim a
successful handoff from the existence of a kernel node. The instrumentation test checks the
Camera2 inventory explicitly and reports failure. A lab USB port re-enumeration can restore it;
root resets are not part of the shipped SDK.

## Device verification

Build `android_example` with `ANDROID_NDK_HOME` set, install its Debug and AndroidTest APKs,
then run `scripts/test-android-hotplug.py --serial SERIAL --device 1-1.2 --vid-pid 0bda:4187
--cycles 3 --output /absolute/evidence/path` (one shell line). This root-only lab harness validates
the leaf device and video interface before disabling that single downstream port, restores the
port in `finally`, and requires the USB address to change. It records offline inventories,
new frame epochs, frame gaps, instrumentation output and any SystemUI USB dialog launches.
It never grants USB permissions or suppresses the chooser. Do not use a hub or touchscreen node.

The harness requires a kernel with a USB port `disable` attribute. This is a software-triggered
USB disconnect/re-enumeration test, not a claim of physical cable or electrical-fault testing.

## USB device labels

USB display names combine the manufacturer and product descriptors, without repeating the
manufacturer when it is already part of the product. Empty descriptors fall back to
`USB Camera (vvvv:pppp)`. Android enumeration adds `· USB bus/address` only for duplicate
names; descriptions retain hexadecimal VID:PID and the device path. The Dish host follows
the same naming rules and passes the display name through to its settings selector.

Display labels do not replace the existing device ID or selection index. Bus/address is a
current-connection discriminator and can change on reinsertion; it is not a persistent port
identity. Reading labels does not request USB access or open a stream. No serial-number
permission is required for naming. Generic firmware descriptors cannot establish which
camera faces the user or the work surface.
