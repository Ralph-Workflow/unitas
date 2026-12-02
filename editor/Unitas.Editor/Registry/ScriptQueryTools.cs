using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json.Nodes;
using Unitas.Scripting;

namespace Unitas.Editor.Mcp
{
    public static class ScriptQueryTools
    {
        public const string QuerySymbolsTool = "scripts.query_symbols";
        public const string FindUsagesTool = "scripts.find_usages";
        public const string SymbolsOrigin = "unitas://scripts/symbols";
        public const string UsagesOrigin = "unitas://scripts/usages";

        public static void Register(McpHost host)
        {
            ArgumentNullException.ThrowIfNull(host);

            host.RegisterTool(
                new ToolDefinition(
                    QuerySymbolsTool,
                    "Query the project's script types by name and return their members, signatures, and serialized fields",
                    QuerySchema(),
                    Scope.ReadProject),
                arguments => HandleQuerySymbols(host, arguments));

            host.RegisterTool(
                new ToolDefinition(
                    FindUsagesTool,
                    "Find every scene, prefab, and asset that uses a script, with object paths and serialized values",
                    QuerySchema(),
                    Scope.ReadProject),
                arguments => HandleFindUsages(host, arguments));
        }

        private static JsonObject QuerySchema()
        {
            return new JsonObject
            {
                ["type"] = "object",
                ["properties"] = new JsonObject
                {
                    ["projectPath"] = new JsonObject
                    {
                        ["type"] = "string",
                    },
                    ["query"] = new JsonObject
                    {
                        ["type"] = "string",
                    },
                    ["path"] = new JsonObject
                    {
                        ["type"] = "string",
                    },
                },
                ["required"] = new JsonArray("query"),
            };
        }

        private static ToolOutput HandleQuerySymbols(McpHost host, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, QuerySymbolsTool);
            string query = RequireQuery(arguments, QuerySymbolsTool);
            string? pathFilter = ProjectAccess.OptionalString(arguments, "path");

            SymbolQueryResult result;
            try
            {
                result = SymbolQuery.QueryProject(root, query, ScriptOptions());
            }
            catch (Exception error) when (error is IOException
                || error is InvalidOperationException
                || error is ArgumentException)
            {
                throw new McpError.InvalidRequest(QuerySymbolsTool + " failed: " + error.Message);
            }

            JsonArray types = new JsonArray();
            foreach (SymbolTypeRecord type in result.Types)
            {
                if (!MatchesPathFilter(root, type.FilePath, pathFilter))
                {
                    continue;
                }

                types.Add(TypeValue(type));
            }

            JsonArray diagnostics = new JsonArray();
            foreach (ScriptDiagnostic diagnostic in result.Diagnostics)
            {
                diagnostics.Add(new JsonObject
                {
                    ["identifier"] = diagnostic.Id,
                    ["severity"] = SeverityLabel(diagnostic.Severity),
                    ["message"] = diagnostic.Message,
                    ["assembly"] = diagnostic.Assembly,
                    ["file"] = diagnostic.File,
                    ["line"] = diagnostic.Line,
                    ["column"] = diagnostic.Column,
                });
            }

            JsonObject payload = new JsonObject
            {
                ["projectRoot"] = result.ProjectRoot,
                ["typeFilter"] = result.TypeFilter ?? string.Empty,
                ["types"] = types,
                ["diagnostics"] = diagnostics,
            };
            return ToolOutput.Untrusted(SymbolsOrigin, payload);
        }

        private static ToolOutput HandleFindUsages(McpHost host, JsonNode arguments)
        {
            string root = ProjectAccess.ResolveRoot(host, arguments, FindUsagesTool);
            string query = RequireQuery(arguments, FindUsagesTool);
            string? pathFilter = ProjectAccess.OptionalString(arguments, "path");

            ContentUsageSearchResult result;
            try
            {
                result = CodeLoop.FindScriptUsages(root, query, ScriptOptions());
            }
            catch (Exception error) when (error is IOException
                || error is InvalidOperationException
                || error is ArgumentException)
            {
                throw new McpError.InvalidRequest(FindUsagesTool + " failed: " + error.Message);
            }

            JsonArray usages = new JsonArray();
            foreach (ContentScriptUsageRecord usage in result.Usages)
            {
                if (!MatchesPathFilter(root, usage.RelativeAssetPath, pathFilter))
                {
                    continue;
                }

                usages.Add(UsageValue(usage));
            }

            JsonObject payload = new JsonObject
            {
                ["projectRoot"] = result.ProjectRoot,
                ["query"] = result.Query,
                ["scriptGuid"] = result.ScriptGuid,
                ["scriptTypeName"] = result.ScriptTypeName,
                ["scriptPath"] = result.ScriptPath,
                ["usageCount"] = usages.Count,
                ["usages"] = usages,
            };
            return ToolOutput.Untrusted(UsagesOrigin, payload);
        }

        private static JsonObject TypeValue(SymbolTypeRecord type)
        {
            JsonArray members = new JsonArray();
            foreach (SymbolMemberRecord member in type.Members)
            {
                members.Add(new JsonObject
                {
                    ["name"] = member.Name,
                    ["kind"] = member.Kind,
                    ["accessibility"] = member.Accessibility,
                    ["isStatic"] = member.IsStatic,
                    ["type"] = member.ReturnOrValueType,
                    ["signature"] = member.Signature,
                    ["attributes"] = StringArray(member.Attributes),
                });
            }

            JsonArray serializedFields = new JsonArray();
            foreach (SerializedFieldRecord field in type.SerializedFields)
            {
                serializedFields.Add(new JsonObject
                {
                    ["name"] = field.Name,
                    ["type"] = field.FieldType,
                    ["declaringType"] = field.DeclaringType,
                    ["accessibility"] = field.Accessibility,
                    ["hasSerializeField"] = field.HasSerializeField,
                    ["isSerializeReference"] = field.IsSerializeReference,
                    ["formerlySerializedAs"] = StringArray(field.FormerlySerializedAs),
                    ["attributes"] = StringArray(field.Attributes),
                });
            }

            return new JsonObject
            {
                ["name"] = type.Name,
                ["namespace"] = type.NamespaceName,
                ["fullName"] = type.FullName,
                ["kind"] = type.Kind,
                ["accessibility"] = type.Accessibility,
                ["assembly"] = type.Assembly,
                ["file"] = type.FilePath,
                ["line"] = type.Line,
                ["baseType"] = type.BaseType,
                ["baseTypeChain"] = StringArray(type.BaseTypeChain),
                ["interfaces"] = StringArray(type.Interfaces),
                ["attributes"] = StringArray(type.Attributes),
                ["isMonoBehaviour"] = type.IsMonoBehaviour,
                ["isScriptableObject"] = type.IsScriptableObject,
                ["isSerializableType"] = type.IsSerializableType,
                ["members"] = members,
                ["serializedFields"] = serializedFields,
            };
        }

        private static JsonObject UsageValue(ContentScriptUsageRecord usage)
        {
            JsonObject serializedFields = new JsonObject();
            List<string> keys = new List<string>(usage.SerializedFields.Keys);
            keys.Sort(StringComparer.Ordinal);
            foreach (string key in keys)
            {
                serializedFields[key] = usage.SerializedFields[key];
            }

            return new JsonObject
            {
                ["assetPath"] = usage.AssetPath,
                ["relativeAssetPath"] = usage.RelativeAssetPath,
                ["assetKind"] = usage.AssetKind,
                ["objectPath"] = usage.ObjectPath,
                ["gameObjectFileId"] = usage.GameObjectFileId,
                ["componentFileId"] = usage.ComponentFileId,
                ["scriptGuid"] = usage.ScriptGuid,
                ["scriptTypeName"] = usage.ScriptTypeName,
                ["enabled"] = usage.Enabled,
                ["serializedFields"] = serializedFields,
            };
        }

        private static JsonArray StringArray(IReadOnlyList<string> values)
        {
            JsonArray array = new JsonArray();
            foreach (string value in values)
            {
                array.Add(value);
            }

            return array;
        }

        private static string RequireQuery(JsonNode arguments, string toolName)
        {
            string? query = ProjectAccess.OptionalString(arguments, "query");
            if (query == null)
            {
                throw new McpError.InvalidParams(toolName + " requires a non-empty 'query' argument");
            }

            return query;
        }

        private static ScriptCompilationOptions ScriptOptions()
        {
            return new ScriptCompilationOptions
            {
                IsEditor = true,
                EmitGeneratedGlue = false,
            };
        }

        private static bool MatchesPathFilter(string root, string path, string? pathFilter)
        {
            if (string.IsNullOrWhiteSpace(pathFilter))
            {
                return true;
            }

            string trimmed = pathFilter!.Trim();
            string filter = trimmed.Replace('\\', '/').TrimEnd('/');
            if (Path.IsPathRooted(trimmed))
            {
                filter = ProjectRelativePath(root, trimmed).Replace('\\', '/').TrimEnd('/');
            }

            string candidate = ProjectRelativePath(root, path).Replace('\\', '/');
            return string.Equals(candidate, filter, StringComparison.Ordinal)
                || candidate.StartsWith(filter + "/", StringComparison.Ordinal);
        }

        private static string ProjectRelativePath(string root, string path)
        {
            if (string.IsNullOrEmpty(path))
            {
                return string.Empty;
            }

            if (!Path.IsPathRooted(path) || !AuditStore.IsPathInsideDirectory(path, root))
            {
                return path;
            }

            return Path.GetRelativePath(root, path);
        }

        private static string SeverityLabel(ScriptDiagnosticSeverity severity)
        {
            switch (severity)
            {
                case ScriptDiagnosticSeverity.Error: return "error";
                case ScriptDiagnosticSeverity.Warning: return "warning";
                default: return "info";
            }
        }
    }
}
