-- SPDX-License-Identifier: MIT OR Apache-2.0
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

local function feed_checksum(state, bytes)
    local low, high, first, second = state[1], state[2], state[3], state[4]
    local function packed_add(a, b)
        return (a % 65536 + b % 65536) % 65536
            + (math.floor(a / 65536) + math.floor(b / 65536)) % 65536 * 65536
    end
    for offset = 0, buffer.len(bytes) - 8, 8 do
        first = (first + 0x93a7) % 65536
        second = (second + 0xa357) % 65536
        local mask = first + second * 65536
        low = bit32.lrotate(packed_add(low, bit32.bxor(buffer.readu32(bytes, offset), mask)), 3)
        high = bit32.lrotate(packed_add(high, bit32.bxor(buffer.readu32(bytes, offset + 4), mask)), 3)
    end
    state[1], state[2], state[3], state[4] = low, high, first, second
end

local function finish_checksum(state)
    local function signed(value)
        return (value + 32768) % 65536 - 32768
    end
    return (signed(state[1]) * signed(state[2])
        + signed(math.floor(state[1] / 65536)) * signed(math.floor(state[2] / 65536))) % 4294967296
end

local function write_index(out, records, index_size, data_end, unicode_names)
    local trailer = if unicode_names then 1024 else 0
    local index, at = buffer.create(index_size + trailer + 28), 0
    local seed = 0
    if unicode_names then
        local initial = { 0, 0, 0, 0 }
        feed_checksum(initial, buffer.create(256))
        seed = bit32.band(finish_checksum(initial), 0x0fffffff)
    end
    for _, record in ipairs(records) do
        local name = record.name
        local length = if unicode_names then buffer.len(name) / 2 else #name
        buffer.writeu16(index, at, length)
        at += 2
        if unicode_names then
            local salt = bit32.band(bit32.bxor(length * length, length, 0x3e13, bit32.rshift(seed, 16), seed), 0xffff)
            local state = salt
            for unit = 0, length - 1 do
                state = (state * 8 + salt + unit) % 65536
                buffer.writeu16(index, at, bit32.bxor(buffer.readu16(name, unit * 2), state))
                at += 2
            end
        else
            for offset = 1, length do
                local key = (bit32.bxor(offset % 256, 250) + offset) % 256
                buffer.writeu8(index, at, bit32.bxor(string.byte(name, offset), key))
                at += 1
            end
        end
        buffer.writeu32(index, at, record.offset)
        buffer.writeu32(index, at + 8, record.size)
        buffer.writeu32(index, at + 12, record.size)
        if unicode_names then buffer.writeu32(index, at + 24, record.checksum) end
        at += if unicode_names then 28 else 24
    end
    at += trailer
    buffer.writestring(index, at, if unicode_names then "FilePackVer3.1\0\0" else "FilePackVer1.0\0\0")
    buffer.writeu32(index, at + 16, #records)
    buffer.writeu32(index, at + 20, data_end)
    out:write(data_end, index)
    out:close()
end

local function has_gbk_as_cp932(text)
    for line in string.gmatch(text, "[^\r\n]+") do
        local private_use, run, longest = false, 0, 0
        for _, point in utf8.codes(line) do
            if point >= 0xe000 and point <= 0xf8ff then private_use = true end
            if point >= 0xff61 and point <= 0xff9f then
                run += 1
                longest = math.max(longest, run)
            else
                run = 0
            end
        end
        if private_use and longest >= 4 then return true end
    end
    return false
end

local function write_launcher_overlay(ctx, input, destination, gbk_paths)
    ctx.check("QLIE text encoding list", gbk_paths == nil or type(gbk_paths) == "table", "Invalid GBK paths")
    gbk_paths = gbk_paths or {}
    for _, path in ipairs(gbk_paths) do
        ctx.check("QLIE text encoding path", type(path) == "string" and #path > 0, "Invalid GBK path")
    end
    local reader = ctx.load("common/silvana_vfs.luau")
    local entries, read, unicode_names = reader.open(ctx, input)
    local function legacy_marker(value)
        return ctx.encoding.decode(ctx.encoding.encode(value, "cp932"), "gbk")
    end
    local voice, speaker_open, speaker_close, alias = legacy_marker("％"),
        legacy_marker("【"), legacy_marker("】"), legacy_marker("＠")
    local function decode_gbk_script(text, is_script)
        local unicode = ctx.encoding.decode(text, "gbk")
        if not is_script then return unicode end
        -- Some launchers encode dialogue in GBK and keep CP932 reader markers.
        -- Interpret them only at native voice and speaker field boundaries.
        return (string.gsub(unicode, "[^\r\n]+", function(line)
            local indent, body = string.match(line, "^([ \t]*)(.*)$")
            local voice_name = string.sub(body, #voice + 1)
            if string.sub(body, 1, #voice) == voice and string.match(voice_name, "^[%w_]") then
                return indent .. "％" .. voice_name
            end
            if string.sub(body, 1, #speaker_open) == speaker_open
                and string.sub(body, -#speaker_close) == speaker_close
            then
                local name = string.sub(body, #speaker_open + 1, -#speaker_close - 1)
                name = string.gsub(name, alias, "＠")
                return indent .. "【" .. name .. "】"
            end
            return line
        end))
    end
    local out = ctx.create(destination)
    local records, position, index_size = {}, 0, 0
    local resources = { s = true, txt = true, dat = true, b = true, png = true, jpg = true, jpeg = true,
        bmp = true, ogv = true, ogg = true, wav = true, mp3 = true, ttf = true, otf = true }
    for _, entry in ipairs(entries) do
        local path = entry.path
        local extension = string.match(path, "%.([a-z0-9]+)$")
        if resources[extension] and not string.match(path, "^savedata/")
            and not string.match(path, "^script/dvdmediacheck/")
            and not string.match(path, "^script/mediacheck/")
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
            local checksum = { 0, 0, 0, 0 }
            local function append(block)
                if unicode_names then feed_checksum(checksum, block) end
                out:write(position, block)
                position += buffer.len(block)
            end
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
                    unicode = decode_gbk_script(text, extension == "s")
                elseif mark ~= 0xfeff then
                    local utf8, decoded = pcall(ctx.encoding.decode, text, "utf8")
                    if utf8 and string.find(decoded, "[\128-\255]") then
                        unicode = if string.sub(decoded, 1, 3) == "\239\187\191"
                            then string.sub(decoded, 4) else decoded
                    elseif not utf8 then
                        local cp932, legacy = pcall(ctx.encoding.decode, text, "cp932")
                        if not cp932 then
                            unicode = decode_gbk_script(text, extension == "s")
                        elseif extension == "s" and has_gbk_as_cp932(legacy) then
                            -- GBK can pass a strict CP932 decoder. A line of
                            -- misdecoded dialogue combines private-use glyphs
                            -- with a long run of half-width kana.
                            local ok, decoded_gbk = pcall(decode_gbk_script, text, true)
                            if ok then unicode = decoded_gbk end
                        end
                    end
                end
                if unicode ~= nil then
                    local native = ctx.encoding.encode(unicode, "utf16le")
                    text = buffer.create(2 + buffer.len(native))
                    buffer.writeu16(text, 0, 0xfeff)
                    buffer.copy(text, 2, native)
                    if buffer.len(text) > 16 * 1024 * 1024 then ctx.fail("BOUNDS", "QLIE text resource is too large") end
                end
                append(text)
            else
                read(entry, append)
            end
            if position >= 1024 * 1024 * 1024 then ctx.fail("BOUNDS", "QLIE overlay exceeds 1 GiB") end
            local name = if unicode_names then ctx.encoding.encode(path, "utf16le") else entry.raw
            records[#records + 1] = { name = name, offset = beginning,
                size = position - beginning, checksum = finish_checksum(checksum) }
            index_size += if unicode_names then 30 + buffer.len(name) else 26 + #name
        end
    end
    ctx.check("QLIE launcher resources", #records > 0 and index_size <= 16 * 1024 * 1024,
        "Launcher has no supported resource archive")
    write_index(out, records, index_size, position, unicode_names)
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
        local configuration = {font_locale = "zh-Hans"}
        if release.launcher ~= nil then
            configuration.mixed_resource_names = "true"
        end
        return {plugin_id = "crysirror-qlie", configuration = configuration}
    end,
}
