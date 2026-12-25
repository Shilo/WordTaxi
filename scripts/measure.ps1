<#
Says what a program and everything it started cost over some seconds. Changes nothing.

  scripts\measure.ps1 -Id 1234 -Seconds 30
  scripts\measure.ps1 -Name discord

Processor time comes from the cycles that Windows counts, because the usual counter only moves in
steps of 15.6 ms and shows 0 for a program that wakes up shortly and often. "Core %" is the part of
one processor core. "Wakes" are the times per second that a thread began to run. "Private" is memory
that nobody else uses and that is in RAM now, "Commit" is what the program asked for, "Shared" is the
rest of its working set, such as files that it has open. "GPU" memory is that of the graphics card.

What a process did before it ended in that time is not counted, so this is for a steady state, not for
a start. On a busy PC some wakes are only threads that go on after they had to wait for a processor.
#>
param(
    [int]$Id,
    [string]$Name,
    [double]$Seconds = 10,
    [switch]$Sum,
    [switch]$NoGpu,
    [switch]$Json
)
#requires -Version 7.0
$ErrorActionPreference = 'Stop'

if (-not ('Weight.Processes' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
namespace Weight {
    public class One {
        public int Id, Parent, Threads, Handles;
        public string Name;
        public long Created, Cycles, Switches, Private, Commit, Shared, Faults;
    }
    public static class Processes {
        [DllImport("ntdll.dll")]
        static extern int NtQuerySystemInformation(int what, IntPtr to, int size, out int needed);
        [DllImport("kernel32.dll")]
        static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
        [DllImport("kernel32.dll")]
        static extern IntPtr GetCurrentThread();
        [DllImport("kernel32.dll")]
        static extern bool GetSystemTimes(out long idle, out long kernel, out long user);

        // The offsets are those of 64-bit Windows.
        public static Dictionary<int, One> All() {
            int size = 1 << 20, needed;
            IntPtr at = Marshal.AllocHGlobal(size);
            try {
                while (NtQuerySystemInformation(5, at, size, out needed) != 0) {
                    Marshal.FreeHGlobal(at);
                    size = Math.Max(needed, size) + (1 << 18);
                    at = Marshal.AllocHGlobal(size);
                }
                var all = new Dictionary<int, One>();
                for (IntPtr p = at; ; ) {
                    var one = new One();
                    one.Threads = Marshal.ReadInt32(p, 4);
                    one.Private = Marshal.ReadInt64(p, 8);
                    one.Cycles = Marshal.ReadInt64(p, 0x18);
                    one.Created = Marshal.ReadInt64(p, 0x20);
                    int length = Marshal.ReadInt16(p, 0x38);
                    IntPtr text = Marshal.ReadIntPtr(p, 0x40);
                    one.Name = text == IntPtr.Zero ? "" : Marshal.PtrToStringUni(text, length / 2);
                    one.Id = (int)Marshal.ReadInt64(p, 0x50);
                    one.Parent = (int)Marshal.ReadInt64(p, 0x58);
                    one.Handles = Marshal.ReadInt32(p, 0x60);
                    one.Faults = (uint)Marshal.ReadInt32(p, 0x80);
                    one.Shared = Marshal.ReadInt64(p, 0x90) - one.Private;
                    one.Commit = Marshal.ReadInt64(p, 0xC8);
                    for (int i = 0; i < one.Threads; i++)
                        one.Switches += (uint)Marshal.ReadInt32(p, 0x100 + 0x50 * i + 0x40);
                    all[one.Id] = one;
                    int next = Marshal.ReadInt32(p);
                    if (next == 0) return all;
                    p = IntPtr.Add(p, next);
                }
            } finally { Marshal.FreeHGlobal(at); }
        }

        // The program and what it started, and what that started.
        public static HashSet<int> Tree(Dictionary<int, One> all, int root) {
            var tree = new HashSet<int> { root };
            for (bool more = true; more; ) {
                more = false;
                foreach (var one in all.Values) {
                    One parent;
                    // A number can be used again, but a child is never older than its parent.
                    if (!tree.Contains(one.Id) && tree.Contains(one.Parent)
                        && all.TryGetValue(one.Parent, out parent) && parent.Created <= one.Created)
                        more |= tree.Add(one.Id);
                }
            }
            return tree;
        }

        // How many cycles Windows counts in a second of work.
        public static double PerSecond() {
            ulong before, after;
            QueryThreadCycleTime(GetCurrentThread(), out before);
            var clock = Stopwatch.StartNew();
            long least = long.MaxValue;
            // The best of some short runs, because the thread may have to wait in one.
            double best = 0;
            for (int i = 0; i < 20; i++) {
                QueryThreadCycleTime(GetCurrentThread(), out before);
                clock.Restart();
                while (clock.ElapsedMilliseconds < 10) least = Math.Min(least, clock.ElapsedTicks);
                QueryThreadCycleTime(GetCurrentThread(), out after);
                best = Math.Max(best, (after - before) / clock.Elapsed.TotalSeconds);
            }
            return best;
        }

        public static long[] Times() {
            long idle, kernel, user;
            GetSystemTimes(out idle, out kernel, out user);
            return new[] { idle, kernel + user };
        }
    }
}
'@
}

function Get-Gpu([System.Collections.Generic.HashSet[int]]$tree) {
    $of = { [int]($_.Name -split '_')[1] }
    $work = @{}; $memory = @{}
    Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Property Name, RunningTime |
        ForEach-Object { $id = & $of; if ($tree.Contains($id)) { $work[$id] += [double]$_.RunningTime } }
    Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUProcessMemory -Property Name, DedicatedUsage |
        ForEach-Object { $id = & $of; if ($tree.Contains($id)) { $memory[$id] += [double]$_.DedicatedUsage } }
    @{ Work = $work; Memory = $memory }
}

$all = [Weight.Processes]::All()
$roots = if ($Id) { @($Id) } else {
    $same = $all.Values | Where-Object { $_.Name -replace '\.exe$' -eq $Name }
    @($same | Where-Object { $_.Parent -notin $same.Id } | ForEach-Object Id)
}
if (-not $roots -or -not $all.ContainsKey($roots[0])) { throw 'That program is not running.' }

$rate = [Weight.Processes]::PerSecond()
$tree = [System.Collections.Generic.HashSet[int]]::new()
foreach ($root in $roots) { $tree.UnionWith([Weight.Processes]::Tree($all, $root)) }
$gpu = if (-not $NoGpu) { Get-Gpu $tree }
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$times = [Weight.Processes]::Times()
$before = [Weight.Processes]::All()
Start-Sleep -Milliseconds ($Seconds * 1000)
$after = [Weight.Processes]::All()
$took = $clock.Elapsed.TotalSeconds
$now = [Weight.Processes]::Times()
foreach ($root in $roots) { $tree.UnionWith([Weight.Processes]::Tree($after, $root)) }
$gpuNow = if (-not $NoGpu) { Get-Gpu $tree }
$gpuTook = $clock.Elapsed.TotalSeconds

$lines = foreach ($one in $after.Values | Where-Object { $tree.Contains($_.Id) } | Sort-Object Created) {
    $was = $before[$one.Id]
    if ($was -and $was.Created -ne $one.Created) { $was = $null }
    [pscustomobject]@{
        Id        = $one.Id
        Name      = $one.Name -replace '\.exe$'
        'Core %'  = [math]::Round(100 * ($one.Cycles - $(if ($was) { $was.Cycles } else { 0 })) / $rate / $took, 3)
        'Wakes/s' = [math]::Round(($one.Switches - $(if ($was) { $was.Switches } else { 0 })) / $took, 1)
        'GPU %'   = if ($gpuNow) { [math]::Round(100 * ($gpuNow.Work[$one.Id] - $gpu.Work[$one.Id]) / 1e7 / $gpuTook, 3) }
        PrivateMB = [math]::Round($one.Private / 1MB, 1)
        CommitMB  = [math]::Round($one.Commit / 1MB, 1)
        SharedMB  = [math]::Round($one.Shared / 1MB, 1)
        GpuMB     = if ($gpuNow) { [math]::Round($gpuNow.Memory[$one.Id] / 1MB, 1) }
        Threads   = $one.Threads
        Handles   = $one.Handles
    }
}
$total = [ordered]@{ Id = $null; Name = "all $(@($lines).Count)" }
foreach ($column in 'Core %', 'Wakes/s', 'GPU %', 'PrivateMB', 'CommitMB', 'SharedMB', 'GpuMB', 'Threads', 'Handles') {
    $total[$column] = [math]::Round(($lines | Measure-Object $column -Sum).Sum, 3)
}
$busy = 1 - ($now[0] - $times[0]) / [math]::Max([long]1, $now[1] - $times[1])
$total = [pscustomobject]$total
if ($Json) {
    [pscustomobject]@{ Seconds = $took; PcBusy = $busy; Total = $total; Processes = $lines } | ConvertTo-Json -Depth 4
} else {
    $(if ($Sum) { $total } else { @($lines) + $total }) | Format-Table -AutoSize | Out-String -Width 200
    'Over {0:N0} s. The whole PC was {1:P0} busy.' -f $took, $busy
}
