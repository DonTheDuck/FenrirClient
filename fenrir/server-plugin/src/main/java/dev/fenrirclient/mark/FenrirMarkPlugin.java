package dev.fenrirclient.mark;

import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.plugin.java.JavaPlugin;
import org.bukkit.plugin.messaging.PluginMessageListener;

/**
 * Tells Fenrir clients which players on this server play Fenrir, so they draw the Fenrir wolf
 * before those names (docs/fenrir-mark.md). A Fenrir client sends {@code fenrir:hello} (its version,
 * UTF-8) on joining; the server answers every Fenrir player with {@code fenrir:users}: a VarInt
 * count, then each UUID as 16 big-endian bytes, the whole list each time it changes.
 */
public final class FenrirMarkPlugin extends JavaPlugin implements Listener, PluginMessageListener {
    static final String HELLO = "fenrir:hello";
    static final String USERS = "fenrir:users";

    /** Fenrir players online, with the version they said. */
    private final Map<UUID, String> fenrir = new ConcurrentHashMap<>();

    @Override
    public void onEnable() {
        getServer().getMessenger().registerIncomingPluginChannel(this, HELLO, this);
        getServer().getMessenger().registerOutgoingPluginChannel(this, USERS);
        getServer().getPluginManager().registerEvents(this, this);
    }

    @Override
    public void onPluginMessageReceived(String channel, Player player, byte[] message) {
        if (!HELLO.equals(channel) || message.length > 64) {
            return;
        }
        fenrir.put(player.getUniqueId(), new String(message, StandardCharsets.UTF_8));
        broadcast();
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        if (fenrir.remove(event.getPlayer().getUniqueId()) != null) {
            broadcast();
        }
    }

    /** The whole list to every Fenrir player online. */
    private void broadcast() {
        byte[] payload = encode(fenrir.keySet());
        for (UUID id : fenrir.keySet()) {
            Player player = getServer().getPlayer(id);
            if (player != null) {
                player.sendPluginMessage(this, USERS, payload);
            }
        }
    }

    static byte[] encode(Iterable<UUID> ids) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        int count = 0;
        for (UUID ignored : ids) {
            count++;
        }
        writeVarInt(out, count);
        ByteBuffer uuid = ByteBuffer.allocate(16);
        for (UUID id : ids) {
            uuid.clear();
            uuid.putLong(id.getMostSignificantBits()).putLong(id.getLeastSignificantBits());
            out.write(uuid.array(), 0, 16);
        }
        return out.toByteArray();
    }

    static void writeVarInt(ByteArrayOutputStream out, int value) {
        while ((value & ~0x7F) != 0) {
            out.write((value & 0x7F) | 0x80);
            value >>>= 7;
        }
        out.write(value);
    }
}
