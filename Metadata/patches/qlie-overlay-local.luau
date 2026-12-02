-- Local resource-only recipe. release.json binds the original directory, archive
-- name, and SHA-256. The patch input is translation.pack or a Silvana launcher
-- named in release.launcher. gbk_paths resolves ambiguous text encodings using
-- file names or directory prefixes ending in "/".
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

local function write_launcher_overlay(ctx, input, destination, gbk_paths)
    ctx.check("QLIE text encoding list", gbk_paths == nil or type(gbk_paths) == "table", "Invalid GBK paths")
    gbk_paths = gbk_paths or {}
    for _, path in ipairs(gbk_paths) do
        ctx.check("QLIE text encoding path", type(path) == "string" and #path > 0, "Invalid GBK path")
    end
    local reader = ctx.load("common/silvana_vfs.luau")
    local entries, read = reader.open(ctx, input)
    local out = ctx.create(destination)
    local records, position, index_size = {}, 0, 0
    local resources = { s = true, txt = true, dat = true, b = true, png = true, jpg = true, jpeg = true,
        bmp = true, ogv = true, ogg = true, wav = true, mp3 = true, ttf = true, otf = true }
    for _, entry in ipairs(entries) do
        local path = entry.path
        local extension = string.match(path, "%.([a-z0-9]+)$")
        if resources[extension] and not string.match(path, "^savedata/")
            and not string.match(path, "^script/dvdmediacheck/")
        then
            if string.match(path, "^/") or string.find(path, ":", 1, true) then
                ctx.fail("PATH", "Absolute member in the launcher")
            end
            for part in string.gmatch(path .. "/", "(.-)/") do
                if part == "" or part == "." or part == ".." then
                    ctx.fail("PATH", "Invalid launcher resource path")
                end
            end
            local convert = false
            if extension == "s" or extension == "txt" or extension == "dat" then
                for _, configured in ipairs(gbk_paths) do
                    local pattern = string.lower(configured)
                    if path == pattern or (string.sub(pattern, -1) == "/" and string.sub(path, 1, #pattern) == pattern) then
                        convert = true
                        break
                    end
                end
            end
            local beginning = position
            local text_resource = extension == "s" or extension == "txt" or path == "system/etc/game.dat"
                or path == "system/voice/voicedata.dat" or path == "system/font/fontdata.dat"
            if convert or text_resource then
                if entry.size > 16 * 1024 * 1024 then ctx.fail("BOUNDS", "QLIE text resource is too large") end
                local text, used = buffer.create(entry.size), 0
                read(entry, function(block)
                    buffer.copy(text, used, block)
                    used += buffer.len(block)
                end)
                local mark = if used >= 2 then buffer.readu16(text, 0) else 0
                local unicode
                if convert then
                    unicode = ctx.encoding.decode(text, "gbk")
                elseif mark ~= 0xfeff then
                    local utf8, decoded = pcall(ctx.encoding.decode, text, "utf8")
                    if utf8 and string.find(decoded, "[\128-\255]") then
                        unicode = if string.sub(decoded, 1, 3) == "\239\187\191"
                            then string.sub(decoded, 4) else decoded
                    elseif not utf8 and not pcall(ctx.encoding.decode, text, "cp932") then
                        unicode = ctx.encoding.decode(text, "gbk")
                    end
                end
                if unicode ~= nil then
                    local native = ctx.encoding.encode(unicode, "utf16le")
                    text = buffer.create(2 + buffer.len(native))
                    buffer.writeu16(text, 0, 0xfeff)
                    buffer.copy(text, 2, native)
                    if buffer.len(text) > 16 * 1024 * 1024 then ctx.fail("BOUNDS", "QLIE text resource is too large") end
                end
                out:write(position, text)
                position += buffer.len(text)
            else
                read(entry, function(block)
                    out:write(position, block)
                    position += buffer.len(block)
                end)
            end
            if position >= 1024 * 1024 * 1024 then ctx.fail("BOUNDS", "QLIE overlay exceeds 1 GiB") end
            records[#records + 1] = { name = entry.raw, offset = beginning, size = position - beginning }
            index_size += 26 + #entry.raw
        end
    end
    ctx.check("QLIE launcher resources", #records > 0 and index_size <= 16 * 1024 * 1024,
        "Launcher has no supported resource archive")
    local index, at = buffer.create(index_size + 28), 0
    for _, record in ipairs(records) do
        local name = record.name
        buffer.writeu16(index, at, #name)
        at += 2
        for offset = 1, #name do
            local key = (bit32.bxor(offset % 256, 250) + offset) % 256
            buffer.writeu8(index, at, bit32.bxor(string.byte(name, offset), key))
            at += 1
        end
        buffer.writeu32(index, at, record.offset)
        buffer.writeu32(index, at + 8, record.size)
        buffer.writeu32(index, at + 12, record.size)
        at += 24
    end
    buffer.writestring(index, at, "FilePackVer1.0\0\0")
    buffer.writeu32(index, at + 16, #records)
    buffer.writeu32(index, at + 20, position)
    out:write(position, index)
    out:close()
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

        local copy = ctx.load("common/copy.luau")
        local destination = join(directory, overlay_name)
        if release.launcher ~= nil then
            ctx.check("QLIE translation launcher", type(release.launcher) == "string"
                and string.match(string.lower(release.launcher), "%.exe$") ~= nil
                and string.find(release.launcher, "[/\\:]") == nil, "Invalid launcher input name")
            if directory ~= "" then ctx.mkdir(directory) end
            write_launcher_overlay(ctx, ctx.open("patch", release.launcher), destination, release.gbk_paths)
        else
            local overlay = ctx.open("patch", archive_name)
            filepack_version(ctx, overlay)
            ctx.copy("patch", archive_name, destination)
        end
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
        return {plugin_id = "crysirror-qlie", configuration = {}}
    end,
}
