using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;

namespace Unitas.Editor.Mcp
{
    public static class DiagnosticsTools
    {
        public const string ToolName = "diagnostics.list";
        public const string Origin = "unitas://diagnostics/list";

        public static void Register(McpHost host)
        {
            ArgumentNullException.ThrowIfNull(host);
            ToolHandler? nativeHandler = host.FindToolHandler(ToolName);
            if (nativeHandler != null)
            {
                host.ReplaceToolHandler(ToolName, arguments => HandleMerged(host, nativeHandler, arguments));
                return;
            }

            host.RegisterTool(Definition(), arguments => HandleManaged(host, arguments));
        }

        public static ToolDefinition Definition()
        {
            return new ToolDefinition(
                ToolName,
                "Report the trust, package, import, script, and play diagnostics of the open project",
                new JsonObject
                {
                    ["type"] = "object",
                    ["properties"] = new JsonObject
                    {
                        ["projectPath"] = new JsonObject
                        {
                            ["type"] = "string",
                        },
                        ["severity"] = new JsonObject
                        {
                            ["type"] = "string",
                        },
                        ["category"] = new JsonObject
                        {
                            ["type"] = "string",
                        },
                        ["pathPrefix"] = new JsonObject
                        {
                            ["type"] = "string",
                        },
                    },
                },
                Scope.ReadProject);
        }

        private static ToolOutput HandleManaged(McpHost host, JsonNode arguments)
        {
            EntryFilter filter = EntryFilter.From(arguments);
            JsonArray merged = new JsonArray();
            foreach (DiagnosticEntry entry in host.Diagnostics.Snapshot())
            {
                JsonObject value = entry.ToValue();
                if (filter.Matches(value))
                {
                    merged.Add(value);
                }
            }

            return ToolOutput.Untrusted(Origin, Payload(merged));
        }

        private static ToolOutput HandleMerged(McpHost host, ToolHandler nativeHandler, JsonNode arguments)
        {
            ToolOutput nativeOutput = nativeHandler(arguments);
            EntryFilter filter = EntryFilter.From(arguments);
            JsonArray merged = new JsonArray();
            if (nativeOutput.Payload is JsonObject nativeMap && nativeMap["diagnostics"] is JsonArray nativeEntries)
            {
                foreach (JsonNode? entry in nativeEntries)
                {
                    if (entry is not JsonObject nativeEntry)
                    {
                        continue;
                    }

                    JsonObject normalized = NormalizePath(nativeEntry);
                    if (filter.Matches(normalized))
                    {
                        merged.Add(normalized);
                    }
                }
            }

            foreach (DiagnosticEntry entry in host.Diagnostics.Snapshot())
            {
                JsonObject value = entry.ToValue();
                if (filter.Matches(value))
                {
                    merged.Add(value);
                }
            }

            return ToolOutput.Untrusted(nativeOutput.Origin, Payload(merged));
        }

        private static JsonObject Payload(JsonArray diagnostics)
        {
            return new JsonObject
            {
                ["diagnostics"] = diagnostics,
                ["count"] = diagnostics.Count,
            };
        }

        private static JsonObject NormalizePath(JsonObject entry)
        {
            JsonObject normalized = (JsonObject)entry.DeepClone();
            string path = ReadString(normalized, "path");
            if (!string.IsNullOrEmpty(path))
            {
                return normalized;
            }

            normalized["path"] = ReadString(normalized, "location");
            return normalized;
        }

        private static string ReadString(JsonObject entry, string field)
        {
            return entry[field] is JsonValue value && value.TryGetValue(out string? text)
                ? text
                : string.Empty;
        }

        private sealed class EntryFilter
        {
            private readonly string? severity;
            private readonly string? category;
            private readonly string? pathPrefix;

            private EntryFilter(string? severity, string? category, string? pathPrefix)
            {
                this.severity = severity;
                this.category = category;
                this.pathPrefix = pathPrefix;
            }

            public static EntryFilter From(JsonNode arguments)
            {
                return new EntryFilter(
                    ProjectAccess.OptionalString(arguments, "severity"),
                    ProjectAccess.OptionalString(arguments, "category"),
                    ProjectAccess.OptionalString(arguments, "pathPrefix"));
            }

            public bool Matches(JsonObject entry)
            {
                if (severity != null
                    && !string.Equals(
                        ReadString(entry, "severity"),
                        severity,
                        StringComparison.OrdinalIgnoreCase))
                {
                    return false;
                }

                if (category != null
                    && !string.Equals(
                        ReadString(entry, "category"),
                        category,
                        StringComparison.OrdinalIgnoreCase))
                {
                    return false;
                }

                if (pathPrefix != null
                    && !ReadString(entry, "path").StartsWith(pathPrefix, StringComparison.Ordinal))
                {
                    return false;
                }

                return true;
            }
        }
    }
}
