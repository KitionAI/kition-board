/**
 * Tessera icons for the board's menu rows (menus.ts), by command id; the editor's own rows (`kit:`)
 * by their name, and the Order, Align and Document theme submenus by their menu path. Registered once, when the
 * editor loads (`main.tsx`); menus, the generated ribbon and the command palette draw them. The
 * Insert rows show the rail's icons, so a row and its tool look alike.
 */
import { registerCommandIcons } from '@kition/base/editor'
import {
  AlignCenterHorizontalIcon,
  ArrowDownIcon,
  ArrowRightLeftIcon,
  ArrowUpIcon,
  BringToFrontIcon,
  ClipboardPasteIcon,
  CompassIcon,
  CopyIcon,
  CopyPlusIcon,
  FileCodeIcon,
  FileSymlinkIcon,
  FilePlusIcon,
  FrameIcon,
  GroupIcon,
  ImageIcon,
  LayersIcon,
  LayoutArrowRightIcon,
  LayoutTemplateIcon,
  LockIcon,
  MonitorIcon,
  MoonIcon,
  PanelRightIcon,
  PencilLineIcon,
  RatioIcon,
  RotateCwIcon,
  Rows3Icon,
  ScanIcon,
  ScissorsIcon,
  SendToBackIcon,
  ShapesIcon,
  SquareDashedMousePointerIcon,
  SunIcon,
  SunMoonIcon,
  TrashIcon,
  UngroupIcon,
  ZoomInIcon,
  ZoomOutIcon,
  type IconComponent,
} from '@kition/tessera/icons/react'
import { TOOLS } from './tools'

const railIcon = (id: string): Record<string, IconComponent> => {
  const icon = TOOLS.find((tool) => tool.id === id)?.icon
  return icon ? { [`tool.${id}`]: icon } : {}
}

registerCommandIcons({
  // Edit
  'edit.cut': ScissorsIcon,
  'edit.copy': CopyIcon,
  'edit.paste': ClipboardPasteIcon,
  'edit.duplicate': CopyPlusIcon,
  'edit.delete': TrashIcon,
  'edit.selectAll': SquareDashedMousePointerIcon,
  // Insert: the rail's icons.
  'tool.shape': ShapesIcon,
  ...['note', 'mindmap', 'text', 'connector', 'pen', 'highlight', 'frame', 'link'].reduce((all, id) => ({ ...all, ...railIcon(id) }), {}),
  'image.insert': ImageIcon,
  'card.add': FileSymlinkIcon,
  'diagram.fromText': FileCodeIcon,
  'preset.open': LayoutTemplateIcon,
  // Arrange
  'element.rotate': RotateCwIcon,
  'frame.fit': FrameIcon,
  'arrange.group': GroupIcon,
  'arrange.ungroup': UngroupIcon,
  'Arrange/Order': LayersIcon,
  'arrange.bringToFront': BringToFrontIcon,
  'arrange.bringForward': ArrowUpIcon,
  'arrange.sendBackward': ArrowDownIcon,
  'arrange.sendToBack': SendToBackIcon,
  'element.reorder': LayersIcon,
  'element.lock': LockIcon,
  'layout.apply': LayoutArrowRightIcon,
  'Arrange/Align': AlignCenterHorizontalIcon,
  'layout.align': AlignCenterHorizontalIcon,
  'layout.distribute': ArrowRightLeftIcon,
  'layout.stack': Rows3Icon,
  // Page
  'page.add': FilePlusIcon,
  'page.rename': PencilLineIcon,
  'page.duplicate': CopyIcon,
  'page.delete': TrashIcon,
  'page.move': ArrowRightLeftIcon,
  // View
  'view.zoomIn': ZoomInIcon,
  'view.zoomOut': ZoomOutIcon,
  'view.zoomToFit': ScanIcon,
  'view.zoomToActual': RatioIcon,
  'view.minimap': CompassIcon,
  'view.stylePanel': PanelRightIcon,
  'View/Document theme': SunMoonIcon,
  'document-theme-app': MonitorIcon,
  'document-theme-light': SunIcon,
  'document-theme-dark': MoonIcon,
})
