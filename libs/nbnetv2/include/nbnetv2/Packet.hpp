#pragma once

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <limits>
#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

namespace nbnetv2 {

inline constexpr std::size_t max_datagram_size = 1200;

class PacketWriter {
public:
    bool writeU8(std::uint8_t value) { return writeUnsigned(value); }
    bool writeU16(std::uint16_t value) { return writeUnsigned(value); }
    bool writeU32(std::uint32_t value) { return writeUnsigned(value); }
    bool writeU64(std::uint64_t value) { return writeUnsigned(value); }

    bool writeFloat(float value)
    {
        static_assert(sizeof(float) == sizeof(std::uint32_t), "32-bit float required");
        static_assert(std::numeric_limits<float>::is_iec559, "IEEE-754 float required");
        std::uint32_t bits = 0;
        std::memcpy(&bits, &value, sizeof(bits));
        return writeU32(bits);
    }

    bool writeBytes(const std::uint8_t* data, std::size_t size)
    {
        if (size > max_datagram_size - bytes_.size() || (size != 0 && data == nullptr))
            return false;
        if (size == 0)
            return true;
        bytes_.insert(bytes_.end(), data, data + size);
        return true;
    }

    bool writeString(std::string_view value)
    {
        if (value.size() > std::numeric_limits<std::uint16_t>::max() ||
            value.size() + sizeof(std::uint16_t) > max_datagram_size - bytes_.size())
            return false;
        if (!writeU16(static_cast<std::uint16_t>(value.size())))
            return false;
        return writeBytes(reinterpret_cast<const std::uint8_t*>(value.data()), value.size());
    }

    const std::vector<std::uint8_t>& data() const noexcept { return bytes_; }
    std::size_t size() const noexcept { return bytes_.size(); }

private:
    template <typename T>
    bool writeUnsigned(T value)
    {
        static_assert(std::is_unsigned<T>::value, "unsigned integer required");
        if (sizeof(T) > max_datagram_size - bytes_.size())
            return false;
        for (std::size_t i = 0; i < sizeof(T); ++i)
            bytes_.push_back(static_cast<std::uint8_t>(value >> (i * 8)));
        return true;
    }

    std::vector<std::uint8_t> bytes_;
};

class PacketReader {
public:
    PacketReader(const std::uint8_t* data, std::size_t size) noexcept
        : data_(data), size_(data == nullptr ? 0 : size)
    {
    }

    explicit PacketReader(const std::vector<std::uint8_t>& data) noexcept
        : PacketReader(data.data(), data.size())
    {
    }

    bool readU8(std::uint8_t& value) { return readUnsigned(value); }
    bool readU16(std::uint16_t& value) { return readUnsigned(value); }
    bool readU32(std::uint32_t& value) { return readUnsigned(value); }
    bool readU64(std::uint64_t& value) { return readUnsigned(value); }

    bool readFloat(float& value)
    {
        std::uint32_t bits = 0;
        if (!readU32(bits))
            return false;
        std::memcpy(&value, &bits, sizeof(value));
        return true;
    }

    bool readBytes(std::uint8_t* destination, std::size_t size)
    {
        if (size > remaining() || (size != 0 && destination == nullptr))
            return false;
        if (size != 0)
            std::memcpy(destination, data_ + offset_, size);
        offset_ += size;
        return true;
    }

    bool readString(std::string& value)
    {
        std::uint16_t length = 0;
        if (!readU16(length) || length > remaining())
            return false;
        if (length == 0)
            value.clear();
        else
            value.assign(reinterpret_cast<const char*>(data_ + offset_), length);
        offset_ += length;
        return true;
    }

    std::size_t remaining() const noexcept { return size_ - offset_; }

private:
    template <typename T>
    bool readUnsigned(T& value)
    {
        static_assert(std::is_unsigned<T>::value, "unsigned integer required");
        if (sizeof(T) > remaining())
            return false;
        value = 0;
        for (std::size_t i = 0; i < sizeof(T); ++i)
            value |= static_cast<T>(data_[offset_++]) << (i * 8);
        return true;
    }

    const std::uint8_t* data_;
    std::size_t size_;
    std::size_t offset_ = 0;
};

} // namespace nbnetv2
