"""Translate GNOME MPRIS commands to lines on the parent's private pipe."""
import os
import sys
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT = "org.mpris.MediaPlayer2"
PLAYER = ROOT + ".Player"
PROPS = "org.freedesktop.DBus.Properties"
DBusGMainLoop(set_as_default=True)
loop = GLib.MainLoop()


class Media(dbus.service.Object):
    def __init__(self):
        name = dbus.service.BusName(ROOT + ".timbre.instance" + str(os.getpid()),
                                    bus=dbus.SessionBus())
        super().__init__(name, "/org/mpris/MediaPlayer2")
        self.props = {
            ROOT: dict(Identity="Timbre", DesktopEntry="timbre", CanRaise=False,
                       CanQuit=False, HasTrackList=False,
                       SupportedUriSchemes=dbus.Array(["file"], signature="s"),
                       SupportedMimeTypes=dbus.Array([], signature="s")),
            PLAYER: dict(PlaybackStatus="Stopped", CanPlay=True, CanPause=True,
                         CanControl=True, CanGoNext=True, CanGoPrevious=True,
                         CanSeek=False, Rate=1., MinimumRate=0.25, MaximumRate=4.,
                         Volume=1., Position=dbus.Int64(0),
                         Metadata=dbus.Dictionary({}, signature="sv"))}

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return self.props[interface]

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, interface, key):
        return self.props[interface][key]

    @dbus.service.signal(PROPS, signature="sa{sv}as")
    def PropertiesChanged(self, interface, values, removed):
        pass

    def read(self, source, condition):
        status = source.readline().strip()
        if not status:
            loop.quit()
            return False
        self.props[PLAYER]["PlaybackStatus"] = status
        self.PropertiesChanged(PLAYER, {"PlaybackStatus": status}, [])
        return True

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        print("PlayPause")

    @dbus.service.method(PLAYER)
    def Pause(self):
        print("Pause")

    @dbus.service.method(PLAYER)
    def Play(self):
        print("Play")

    @dbus.service.method(PLAYER)
    def Stop(self):
        print("Stop")

    @dbus.service.method(PLAYER)
    def Next(self):
        print("Next")

    @dbus.service.method(PLAYER)
    def Previous(self):
        print("Previous")


media = Media()
GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, media.read)
loop.run()
