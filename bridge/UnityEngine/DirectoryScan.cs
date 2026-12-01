using System;
using System.Collections.Generic;
using System.IO;

namespace UnityEngine
{
    /// Walks a directory tree for content without entering build-output or
    /// version-control directories. Those hold no game content and can hold
    /// hundreds of thousands of files, so a recursive scan that enters them
    /// stalls on any tree that carries build artifacts.
    public static class DirectoryScan
    {
        public static void CollectFiles(string root, string searchPattern, List<string> results)
        {
            if (string.IsNullOrEmpty(root) || !Directory.Exists(root))
            {
                return;
            }

            string[] files;
            try
            {
                files = Directory.GetFiles(root, searchPattern);
            }
            catch (IOException)
            {
                return;
            }
            catch (UnauthorizedAccessException)
            {
                return;
            }

            for (int i = 0; i < files.Length; i++)
            {
                results.Add(Path.GetFullPath(files[i]));
            }

            foreach (string subdir in EnumerateDirectories(root))
            {
                CollectFiles(subdir, searchPattern, results);
            }
        }

        public static void CollectDirectories(string root, List<string> results)
        {
            if (string.IsNullOrEmpty(root) || !Directory.Exists(root))
            {
                return;
            }

            foreach (string subdir in EnumerateDirectories(root))
            {
                results.Add(subdir);
                CollectDirectories(subdir, results);
            }
        }

        private static List<string> EnumerateDirectories(string root)
        {
            string[] subdirs;
            try
            {
                subdirs = Directory.GetDirectories(root);
            }
            catch (IOException)
            {
                return new List<string>();
            }
            catch (UnauthorizedAccessException)
            {
                return new List<string>();
            }

            Array.Sort(subdirs, StringComparer.Ordinal);
            List<string> kept = new List<string>(subdirs.Length);
            for (int i = 0; i < subdirs.Length; i++)
            {
                if (IsBuildOutputDirectory(Path.GetFileName(subdirs[i])))
                {
                    continue;
                }

                kept.Add(subdirs[i]);
            }

            return kept;
        }

        public static bool IsBuildOutputDirectory(string name)
        {
            switch (name)
            {
                case "bin":
                case "obj":
                case "target":
                case "node_modules":
                case ".git":
                case ".svn":
                case ".hg":
                case "Library":
                case "Temp":
                case "Logs":
                case "Build":
                case "Builds":
                    return true;
                default:
                    return false;
            }
        }
    }
}
