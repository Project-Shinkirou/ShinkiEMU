-- Local resource-only recipe. The patch input directory contains translation.pack
-- and release.json with {directory, source_name, source_sha256, executable?}.
-- directory is "" or the spelling of GameData in the source installation.

local archive_name = "translation.pack"
local overlay_name = "zz-shinki-translation.pack"

local function join(directory, name)
    if directory == "" then
        return name
    end
    return directory .. "/" .. name
end

local function volume_name(name)
    return type(name) == "string"
        and string.find(name, "[/\\:]") == nil
        and (string.match(string.lower(name), "%.pack$")
            or string.match(string.lower(name), "%.pac$")) ~= nil
end

local function filepack_version(ctx, input)
    local size = input:size()
    ctx.check("FilePack footer", size > 28, "Archive has no index")
    local footer = input:read(size - 28, 28)
    local signature = buffer.readstring(footer, 0, 16)
    local supported = signature == "FilePackVer1.0\0\0"
        or signature == "FilePackVer2.0\0\0"
        or signature == "FilePackVer3.0\0\0"
        or signature == "FilePackVer3.1\0\0"
    local count = buffer.readu32(footer, 16)
    local offset = buffer.readu32(footer, 20) + buffer.readu32(footer, 24) * 4294967296
    ctx.check("FilePack index", supported and count > 0 and offset < size - 28,
        "Expected a supported FilePack archive with a bounded index")
end

return {
    id = "qlie-overlay-local",
    version = 1,
    title = "QLIE 汉化资源覆盖",
    apply = function(ctx)
        local manifest = ctx.open("patch", "release.json")
        ctx.check("Release manifest size", manifest:size() <= 16384, "Invalid release manifest")
        local release = ctx.json.decode(buffer.tostring(manifest:read(0, manifest:size())))
        ctx.check("Source release", type(release) == "table"
            and type(release.directory) == "string"
            and (release.directory == "" or string.lower(release.directory) == "gamedata")
            and volume_name(release.source_name)
            and type(release.source_sha256) == "string" and #release.source_sha256 == 64
            and string.match(release.source_sha256, "^[0-9a-f]+$") ~= nil,
            "Select the release and its original archive fingerprint")

        local directory = release.directory
        local executable = release.executable
        ctx.check("Original executable", executable == nil or (type(executable) == "string"
            and string.match(string.lower(executable), "%.exe$") ~= nil
            and string.find(executable, "[/\\:]") == nil),
            "Use the filename of the original executable when the format requires it")
        local original = ctx.open("source", join(directory, release.source_name))
        ctx.check("Source archive SHA-256", original:sha256() == release.source_sha256,
            "The selected installation does not match the translation release")
        filepack_version(ctx, original)

        local volumes = {}
        for _, entry in ipairs(ctx.list("source", directory)) do
            if entry.kind == "file" and volume_name(entry.name) then
                -- CrySirror mounts dataN first, then every named volume in
                -- lowercase lexical order. The overlay must be the last mount.
                ctx.check("QLIE overlay order", string.lower(entry.name) < overlay_name,
                    "An existing archive would mask or conflict with the translation overlay")
                table.insert(volumes, join(directory, entry.name))
            end
        end

        local overlay = ctx.open("patch", archive_name)
        filepack_version(ctx, overlay)

        local copy = ctx.load("common/copy.luau")
        copy.files(ctx, "source", volumes)
        if executable then
            ctx.copy("source", executable, executable)
        end
        for _, entry in ipairs(ctx.list("source", "")) do
            local name = string.lower(entry.name)
            if entry.kind == "file" and name == "key.fkey" then
                ctx.copy("source", entry.name, entry.name)
            elseif entry.kind == "directory" and name == "dll" then
                for _, companion in ipairs(ctx.list("source", entry.name)) do
                    if companion.kind == "file" and string.lower(companion.name) == "key.fkey" then
                        copy.files(ctx, "source", {join(entry.name, companion.name)})
                    end
                end
            end
        end
        local function copy_movies(parent)
            for _, entry in ipairs(ctx.list("source", parent)) do
                if entry.kind == "directory" and string.lower(entry.name) == "movie" then
                    local movie = join(parent, entry.name)
                    copy.tree(ctx, "source", movie, movie, function(_, kind)
                        return kind == "directory" or kind == "file"
                    end)
                end
            end
        end
        copy_movies("")
        if directory ~= "" then
            copy_movies(directory)
        end
        ctx.copy("patch", archive_name, join(directory, overlay_name))
        return {plugin_id = "crysirror-qlie", configuration = {}}
    end,
}
