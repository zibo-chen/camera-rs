#!/usr/bin/env python3
"""Root-only lab test: disconnect one verified USB camera port, always restore it.

Requires the diagnostic APK + instrumentation APK from android_example.
Does not grant USB permissions, dismiss dialogs, or change default USB handlers.
The report distinguishes driver recovery from absence of system USB dialogs.
"""
import argparse
import json
from pathlib import Path
import re
import shlex
import subprocess
import time


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--serial', required=True)
    p.add_argument('--device', required=True, help='USB topology name, e.g. 1-1.2')
    p.add_argument('--vid-pid', required=True, help='Expected hexadecimal identity, e.g. 0bda:4187')
    p.add_argument('--cycles', type=int, default=3)
    p.add_argument('--offline-seconds', type=float, default=6)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    if not re.fullmatch(r'\d+-\d+(?:\.\d+)*', a.device):
        p.error('Explicit leaf USB device required')
    if not re.fullmatch(r'[0-9a-fA-F]{4}:[0-9a-fA-F]{4}', a.vid_pid):
        p.error('VID:PID required')
    if not 1 <= a.cycles <= 10 or not 1 <= a.offline_seconds <= 30:
        p.error('Use 1..10 cycles and 1..30 offline seconds')
    a.output.mkdir(parents=True, exist_ok=True)
    adb = ['adb', '-s', a.serial]
    def shell(command):
        return subprocess.check_output(adb + ['shell', command], text=True, timeout=20).strip()
    def root(command):
        return shell('su 0 sh -c ' + shlex.quote(command))
    device = '/sys/bus/usb/devices/' + a.device
    vid, pid = a.vid_pid.lower().split(':')
    assert shell(f'cat {device}/idVendor') == vid
    assert shell(f'cat {device}/idProduct') == pid
    assert shell(f'cat {device}/bDeviceClass') != '09', 'Refusing to disconnect a hub'
    interfaces = shell(f'cat {device}/*/bInterfaceClass')
    assert '0e' in interfaces.split(), 'Device has no USB video interface'
    parent, _, port_number = a.device.rpartition('.')
    if not parent:
        bus, port_number = a.device.split('-')
        parent = f'usb{bus}'
        port = f'/sys/bus/usb/devices/{bus}-0:1.0/usb{bus}-port{port_number}/disable'
    else:
        port = f'/sys/bus/usb/devices/{parent}:1.0/{parent}-port{port_number}/disable'
    assert root(f'cat {port}') == '0', 'Port must initially be enabled'
    report = {'serial': a.serial, 'device': a.device, 'vidPid': a.vid_pid,
              'method': 'USB downstream port disable/enable', 'cycles': [], 'dialogs': []}
    marker = '/data/data/com.medivh.camera.demo/files/hotplug-'
    root(f'rm -f {marker}ready {marker}recovered')
    log = open(a.output / 'instrumentation.txt', 'w')
    logcat = open(a.output / 'logcat.txt', 'w')
    capture = subprocess.Popen(adb + ['logcat', '-T', '1', '-v', 'threadtime'], stdout=logcat, stderr=subprocess.STDOUT)
    test = subprocess.Popen(adb + ['shell', 'am', 'instrument', '-w', '-e', 'class',
        'com.medivh.camera.BackendInstrumentedTest#camera2HotplugRecoversWithoutRestartingTheReader',
        '-e', 'hotplugCycles', str(a.cycles),
        'com.medivh.camera.demo.test/androidx.test.runner.AndroidJUnitRunner'], stdout=log, stderr=subprocess.STDOUT)
    def wait(predicate, seconds):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            if predicate(): return
            if test.poll() is not None: raise RuntimeError('Instrumentation ended early; see log')
            time.sleep(.3)
        raise TimeoutError('Device test timed out')
    def foreground():
        value = shell("dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'")
        if re.search(r'Usb(?:Resolver|Confirm|Permission)Activity', value):
            if value not in report['dialogs']: report['dialogs'].append(value)
        return value
    try:
        wait(lambda: root(f'test -f {marker}ready && echo ready || true') == 'ready', 40)
        for cycle in range(1, a.cycles + 1):
            before = shell(f'cat {device}/devnum')
            root(f'echo 1 > {port}')
            time.sleep(1)
            assert root(f'test ! -e {device} && echo removed || true') == 'removed', 'USB device did not disappear'
            offline = shell('dumpsys media.camera')
            (a.output / f'cycle-{cycle}-offline-camera.txt').write_text(offline)
            time.sleep(max(0, a.offline_seconds - 1))
            foreground()
            begin = time.monotonic()
            root(f'echo 0 > {port}')
            def recovered():
                foreground()
                return root(f'cat {marker}recovered 2>/dev/null || true') == str(cycle)
            wait(recovered, 35)
            after = shell(f'cat {device}/devnum')
            report['cycles'].append({'cycle': cycle, 'previousUsbAddress': before, 'newUsbAddress': after,
                'recoveryMs': round((time.monotonic() - begin) * 1000), 'foreground': foreground()})
            assert before != after, 'USB address did not change; not a full re-enumeration'
            time.sleep(1)
        test.wait(timeout=15)
        log.flush()
        report['capturePassed'] = 'OK (1 test)' in (a.output / 'instrumentation.txt').read_text()
        assert report['capturePassed'], 'Instrumentation failed'
    finally:
        root(f'echo 0 > {port}')
        if test.poll() is None: test.terminate()
        capture.terminate()
        capture.wait(timeout=5)
        log.close(); logcat.close()
        text = (a.output / 'logcat.txt').read_text(errors='replace')
        report['dialogLaunches'] = [line for line in text.splitlines() if 'START u0' in line and re.search(r'Usb(?:Resolver|Confirm|Permission)Activity', line)]
        report['noUsbDialog'] = not report['dialogs'] and not report['dialogLaunches']
        report['portRestored'] = root(f'cat {port}') == '0'
        (a.output / 'summary.json').write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n')
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report['capturePassed'] and report['noUsbDialog'] else 1

if __name__ == '__main__':
    raise SystemExit(main())
