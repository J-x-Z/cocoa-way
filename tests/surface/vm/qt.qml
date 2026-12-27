import QtQuick
import QtQuick.Window

Window {
    width: 480
    height: 300
    flags: Qt.Window | Qt.FramelessWindowHint
    visible: true
    property int stage: 0
    color: ["#ff0000", "#0000ff", "#00ff00", "#ff00ff"][stage]

    MouseArea {
        anchors.fill: parent
        focus: true
        property bool pressedHere: false
        property bool typed: false
        function hit(mouse) {
            return Math.abs(mouse.x - 173) < 2 && Math.abs(mouse.y - 89) < 2
        }
        onPressed: mouse => { pressedHere = hit(mouse) && stage === 0 }
        onReleased: mouse => { stage = pressedHere && hit(mouse) ? 1 : 3 }
        Keys.onPressed: event => { typed = stage === 1 && event.key === Qt.Key_K && !event.isAutoRepeat }
        Keys.onReleased: event => { stage = typed && event.key === Qt.Key_K && !event.isAutoRepeat ? 2 : 3 }
    }
}
