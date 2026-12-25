using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

namespace Anathema.Launcher
{
    internal static class Program
    {
        [STAThread]
        private static int Main()
        {
            var files = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "files");
            var app = Path.Combine(files, "Anathema.exe");
            // moved out of its folder, or opened from inside the zip, where Windows unpacks only this one file
            if (!File.Exists(app))
            {
                return Say("Anathema.exe needs the folder \"files\" beside it. Unpack the download again and open it there.");
            }
            try
            {
                var start = new ProcessStartInfo(app, Arguments(Environment.CommandLine)) { UseShellExecute = false, WorkingDirectory = files };
                using (var p = Process.Start(start))
                {
                    p.WaitForExit();
                    return p.ExitCode;
                }
            }
            catch (Win32Exception)
            {
                return Say("Windows didn’t let Anathema start. Unpack the download again. If it still doesn’t start, check your virus scanner.");
            }
        }

        private static int Say(string text)
        {
            MessageBox.Show(text, "Anathema", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return 1;
        }

        /// <summary>The command line without this program's name, exactly as it was given.</summary>
        private static string Arguments(string line)
        {
            var end = line.StartsWith("\"", StringComparison.Ordinal) ? line.IndexOf('"', 1) : line.IndexOf(' ');
            return end < 0 ? "" : line.Substring(end + 1).TrimStart();
        }
    }
}
