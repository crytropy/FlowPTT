param(
  [int]$Rounds = 8,
  [Parameter(Mandatory, Position = 0, ValueFromRemainingArguments)][string[]]$Exe
)
$ErrorActionPreference = 'Stop'
if ([IntPtr]::Size -ne 8) {
  'Run this in 64-bit PowerShell: it reads the process list of 64-bit Windows.'
  exit 1
}

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

public class ProcessorUse {
  public string Program;
  public double Milliseconds;
}

public class SuspendedStart {
  public double Milliseconds;
  public List<ProcessorUse> Programs = new List<ProcessorUse>();
}

public static class ProcessStartWatch {
  const int EveryProcess = 5;
  const int BufferTooSmall = unchecked((int)0xC0000004);
  const int NextEntry = 0, Cycles = 24, Created = 32, NameBytes = 56, NamePointer = 64, ProcessId = 80;
  const uint CreateSuspended = 4;
  const long IdleProcess = 0;
  const uint Signaled = 0;

  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb; public string lpReserved, lpDesktop, lpTitle;
    public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
    public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }

  [DllImport("ntdll.dll")] static extern int NtQuerySystemInformation(int kind, IntPtr buffer, int length, out int needed);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
  [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool CreateProcessW(string program, StringBuilder commandLine, IntPtr processSecurity, IntPtr threadSecurity, bool inherit, uint flags, IntPtr environment, string folder, ref STARTUPINFO startup, out PROCESS_INFORMATION made);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

  class ProgramCycles { public string Program; public ulong Cycles; }

  static Dictionary<string, ProgramCycles> CyclesOfEveryProcess() {
    int length = 1 << 20;
    while (true) {
      IntPtr buffer = Marshal.AllocHGlobal(length);
      try {
        int needed;
        int status = NtQuerySystemInformation(EveryProcess, buffer, length, out needed);
        if (status == BufferTooSmall) { length = needed + (1 << 16); continue; }
        if (status != 0) throw new Win32Exception("NtQuerySystemInformation: 0x" + status.ToString("X8"));
        var all = new Dictionary<string, ProgramCycles>();
        long at = buffer.ToInt64();
        while (true) {
          IntPtr entry = new IntPtr(at);
          IntPtr name = Marshal.ReadIntPtr(entry, NamePointer);
          long id = Marshal.ReadIntPtr(entry, ProcessId).ToInt64();
          if (id != IdleProcess) {
            var one = new ProgramCycles();
            one.Program = name == IntPtr.Zero ? "process " + id : Marshal.PtrToStringUni(name, (ushort)Marshal.ReadInt16(entry, NameBytes) / 2);
            one.Cycles = (ulong)Marshal.ReadInt64(entry, Cycles);
            all[id + "/" + Marshal.ReadInt64(entry, Created)] = one;
          }
          int next = Marshal.ReadInt32(entry, NextEntry);
          if (next == 0) return all;
          at += next;
        }
      } finally { Marshal.FreeHGlobal(buffer); }
    }
  }

  public static double CyclesPerMillisecond() {
    ulong from, to;
    var clock = Stopwatch.StartNew();
    QueryThreadCycleTime(GetCurrentThread(), out from);
    while (clock.ElapsedMilliseconds < 300) { }
    QueryThreadCycleTime(GetCurrentThread(), out to);
    return (to - from) / clock.Elapsed.TotalMilliseconds;
  }

  public static SuspendedStart Start(string path, double cyclesPerMillisecond) {
    var startup = new STARTUPINFO();
    startup.cb = Marshal.SizeOf(typeof(STARTUPINFO));
    PROCESS_INFORMATION made;
    var result = new SuspendedStart();
    Dictionary<string, ProgramCycles> before = CyclesOfEveryProcess();
    var clock = Stopwatch.StartNew();
    bool started = CreateProcessW(path, new StringBuilder("\"" + path + "\""), IntPtr.Zero, IntPtr.Zero, false, CreateSuspended, IntPtr.Zero, null, ref startup, out made);
    int error = Marshal.GetLastWin32Error();
    result.Milliseconds = clock.Elapsed.TotalMilliseconds;
    Dictionary<string, ProgramCycles> after = CyclesOfEveryProcess();
    if (!started) throw new Win32Exception(error);
    try {
      if (!TerminateProcess(made.hProcess, 1)) throw new Win32Exception(Marshal.GetLastWin32Error());
      if (WaitForSingleObject(made.hProcess, 10000) != Signaled) throw new TimeoutException("Process " + made.dwProcessId + " was made suspended and has not ended; end it by hand.");
    } finally {
      CloseHandle(made.hThread);
      CloseHandle(made.hProcess);
    }

    var used = new Dictionary<string, double>();
    foreach (var pair in after) {
      ProgramCycles earlier;
      ulong since = before.TryGetValue(pair.Key, out earlier) ? pair.Value.Cycles - earlier.Cycles : pair.Value.Cycles;
      double sum;
      used.TryGetValue(pair.Value.Program, out sum);
      used[pair.Value.Program] = sum + since / cyclesPerMillisecond;
    }
    foreach (var pair in used) {
      var use = new ProcessorUse();
      use.Program = pair.Key;
      use.Milliseconds = pair.Value;
      result.Programs.Add(use);
    }
    result.Programs.Sort((left, right) => right.Milliseconds.CompareTo(left.Milliseconds));
    return result;
  }
}
'@

$paths = @($Exe | ForEach-Object { (Resolve-Path $_).Path })
$cyclesPerMillisecond = [ProcessStartWatch]::CyclesPerMillisecond()
$leastListed = 2
foreach ($round in 1..$Rounds) {
  foreach ($path in $paths) {
    $start = [ProcessStartWatch]::Start($path, $cyclesPerMillisecond)
    $busy = @($start.Programs | Where-Object { $_.Milliseconds -ge $leastListed } | ForEach-Object { '{0} {1:N0} ms' -f $_.Program, $_.Milliseconds })
    '{0:HH:mm:ss} round {1}, {2}: made in {3:N0} ms; processor: {4}' -f (Get-Date), $round, $path, $start.Milliseconds,
      $(if ($busy) { $busy -join ', ' } else { "no program with $leastListed ms" })
  }
}
