local vfs = {}
local u32_max = 4294967296
local chunk_size = 65536

local function require_layout(ctx, condition, detail)
    if not condition then ctx.fail("UNSUPPORTED_INPUT", detail) end
end

local function lcg(input, first, stop, seed, increment)
    for at = first, stop - 4, 4 do
        seed = (seed * 1664525 + increment) % u32_max
        buffer.writeu32(input, at, bit32.bxor(seed, buffer.readu32(input, at)))
    end
end

local function lzss(ctx, input, first, stored, expected)
    local output = buffer.create(expected)
    local ring = buffer.create(4096)
    buffer.fill(ring, 0, 32, 4078)
    local read, write, cursor = first, 0, 4078
    local ending = first + stored
    local function emit(value)
        buffer.writeu8(output, write, value)
        write += 1
        buffer.writeu8(ring, cursor, value)
        cursor = (cursor + 1) % 4096
    end
    while write < expected do
        require_layout(ctx, read < ending, "Truncated Silvana loader window")
        local flags = buffer.readu8(input, read)
        read += 1
        for bit = 0, 7 do
            if write == expected then break end
            if bit32.btest(flags, bit32.lshift(1, bit)) then
                require_layout(ctx, read < ending, "Truncated Silvana loader literal")
                emit(buffer.readu8(input, read))
                read += 1
            else
                require_layout(ctx, read + 2 <= ending, "Truncated Silvana loader back-reference")
                local high = buffer.readu8(input, read + 1)
                local source = buffer.readu8(input, read) + bit32.band(high, 240) * 16
                local length = bit32.band(high, 15) + 3
                require_layout(ctx, write + length <= expected, "Silvana loader exceeds its extent")
                read += 2
                for index = 0, length - 1 do
                    emit(buffer.readu8(ring, (source + index) % 4096))
                end
            end
        end
    end
    return output
end

local function archive_key(ctx, parsed)
    local loader, marker
    for _, section in ipairs(parsed.sections) do
        if section.name == ".adata" then loader = section end
        if section.name == ".Silvana" then marker = section end
    end
    require_layout(ctx, parsed.machine == 0x14c and marker ~= nil and loader ~= nil,
        "Unsupported Silvana PE32 sections")
    local stub = parsed.entry_rva - 8
    local inside = stub - loader.rva
    require_layout(ctx, inside >= 0 and inside <= loader.size - 0x1340
        and loader.size <= 1024 * 1024, "Unsupported Silvana PE32 loader layout")
    local code = parsed.reader:bytes(loader.offset + inside, loader.size - inside)
    -- The supported stub has a short entry jump, then a two-call loader
    -- descriptor. Offsets are relative to the relocated .adata section.
    require_layout(ctx, buffer.readu16(code, 8) == 0x16eb and buffer.readu8(code, 0x12d8) == 0x60
        and buffer.readu8(code, 0x12d9) == 0xe8 and buffer.readu8(code, 0x132d) == 0xe8,
        "Unsupported Silvana loader entry")
    local config, block = 0x12de, 0x1332
    local expected, stored = buffer.readu32(code, block), buffer.readu32(code, block + 4)
    local ending = block + 12 + stored
    local aligned_end = math.ceil(ending / 4) * 4
    require_layout(ctx, expected >= 0x80 and expected <= 1024 * 1024
        and stored > 0 and aligned_end <= buffer.len(code), "Invalid Silvana loader extent")
    local base = parsed.base + stub
    lcg(code, 0x133c, aligned_end, base + block, 1013904245)
    local body = lzss(ctx, code, block + 12, stored, expected)
    local setup_key = buffer.create(15)
    buffer.copy(setup_key, 0, body, config + 0x71 - block, 15)
    local sealed = buffer.create(64)
    buffer.copy(sealed, 0, code, config, 64)
    local settings = ctx.crypto.newdes(sealed, setup_key, false)
    local previous = 0x37
    for at = 0, 63 do
        local value = buffer.readu8(settings, at)
        buffer.writeu8(settings, at, bit32.bxor(value, previous))
        previous = value
    end
    local address = buffer.readu32(settings, 0x2c)
    local offset = address - base - block
    require_layout(ctx, offset >= 0 and offset <= expected - 512, "Silvana archive key outside loader")
    local key_page = buffer.create(512)
    buffer.copy(key_page, 0, body, offset, 512)
    lcg(key_page, 0, 512, address, 1013904223)
    local key = buffer.create(15)
    buffer.copy(key, 0, key_page, 32, 15)
    return key
end

function vfs.open(ctx, source)
    local pe = ctx.load("common/pe.luau")
    local parsed = pe.parse(ctx, source)
    local file = parsed.reader
    local size = file:size()
    require_layout(ctx, size >= 44 and size < 1024 * 1024 * 1024, "Invalid Silvana archive extent")
    local tail = file:bytes(size - 44, 44)
    local length = buffer.readu32(tail, 0)
    local names = buffer.readu32(tail, 12)
    local start, count = buffer.readu32(tail, 8), buffer.readu32(tail, 16)
    require_layout(ctx, buffer.readu32(tail, 40) == 0xcafebabe and buffer.readu32(tail, 20) == size
        and length > 0 and length <= 16 * 1024 * 1024 and count > 0 and count <= 65536
        and names + count * 16 <= length and start >= parsed.overlay and start <= size - 44 - length,
        "Unsupported Silvana resource directory")
    local key = archive_key(ctx, parsed)
    local directory = ctx.crypto.newdes(file:bytes(start, length), key, true)
    local pool = buffer.readstring(directory, 0, names)
    local entries, seen, unicode_names = {}, {}, false
    for index = 0, count - 1 do
        local row = names + index * 16
        local name = buffer.readu32(directory, row)
        local last = string.find(pool, "\0", name + 1, true)
        require_layout(ctx, name < names and last ~= nil and last > name + 1, "Invalid Silvana resource name")
        local raw = string.sub(pool, name + 1, last - 1)
        local encoded = buffer.fromstring(raw)
        local cp932, path = pcall(ctx.encoding.decode, encoded, "cp932")
        if not cp932 then
            path = ctx.encoding.decode(encoded, "gbk")
            unicode_names = true
        end
        path = string.lower(string.gsub(path, "\\", "/"))
        require_layout(ctx, #raw <= 1024 and not seen[path], "Duplicate or oversized Silvana resource name")
        seen[path] = true
        entries[#entries + 1] = { path = path, raw = raw, offset = buffer.readu32(directory, row + 4),
            size = buffer.readu32(directory, row + 8), flags = buffer.readu32(directory, row + 12) }
    end
    local function read(entry, consume)
        if entry.size == 0 then
            require_layout(ctx, entry.offset >= parsed.overlay and entry.offset <= start,
                "Invalid empty Silvana resource")
            return
        end
        local blocks = math.ceil(entry.size / chunk_size)
        local lengths = entry.offset - blocks * 4
        require_layout(ctx, entry.flags == 0x33 and entry.size <= 512 * 1024 * 1024
            and lengths >= parsed.overlay and entry.offset <= start, "Unsupported Silvana resource extent")
        local sizes = file:bytes(lengths, blocks * 4)
        local offset = entry.offset
        for index = 0, blocks - 1 do
            ctx.check_cancelled()
            local stored = buffer.readu32(sizes, index * 4)
            local is_raw = stored >= 2147483648
            if is_raw then stored -= 2147483648 end
            local expected = math.min(chunk_size, entry.size - index * chunk_size)
            require_layout(ctx, stored > 0 and stored <= 1024 * 1024 and offset <= start - stored,
                "Invalid Silvana resource block")
            local block = ctx.crypto.newdes(file:bytes(offset, stored), key, true)
            if is_raw then
                require_layout(ctx, stored == expected, "Invalid raw Silvana resource block")
            else
                block = ctx.codec.inflate(block, expected)
            end
            consume(block)
            offset += stored
        end
    end
    return entries, read, unicode_names
end

return vfs
